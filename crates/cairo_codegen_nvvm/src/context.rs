use crate::target;
use crate::builder::Builder;
use crate::llvm;
use crate::llvm::{Type, Value};
use tracing::trace;
use cairo_lang_sierra::{
    extensions::core::{CoreLibfunc, CoreType},
    program::Program,
    program_registry::ProgramRegistry,
};
use cairo_lang_sierra_to_casm::metadata::MetadataComputationConfig;
use cairo_lang_sierra_type_size::ProgramRegistryInfo;
use cairo_native::{
    clone_option_mut,
    error::{Error, panic::ToNativeAssertError},
    metadata::{MetadataStorage, gas::GasMetadata, runtime_bindings::RuntimeBindingsMeta},
    module::NativeModule,
    native_assert,
    statistics::Statistics,
    utils::{run_pass_manager, walk_ir::walk_mlir_operations},
};
use melior::{
    Context,
    dialect::DialectRegistry,
    ir::{
        Attribute, AttributeLike, Block, Identifier, Location, Module, Region,
        attribute::StringAttribute,
        operation::{OperationBuilder, OperationPrintingFlags},
    },
    utility::{register_all_dialects, register_all_llvm_translations, register_all_passes},
};
use mlir_sys::{
    MlirLLVMDIEmissionKind_MlirLLVMDIEmissionKindFull,
    MlirLLVMDINameTableKind_MlirLLVMDINameTableKindDefault, mlirDisctinctAttrCreate,
    mlirLLVMDICompileUnitAttrGet, mlirLLVMDIFileAttrGet, mlirLLVMDIModuleAttrGet,
};
use nvvm::NvvmOption;
use std::{path::PathBuf, str::FromStr, time::Instant};

/// Context of IRs, dialects and passes for Cairo programs compilation.
#[derive(Debug, Eq, PartialEq)]
pub struct NativeContext {
    context: Context,
}

unsafe impl Send for NativeContext {}
unsafe impl Sync for NativeContext {}

impl Default for NativeContext {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeContext {
    pub fn new() -> Self {
        let context = initialize_mlir();
        Self { context }
    }

    pub const fn context(&self) -> &Context {
        &self.context
    }

    /// Compiles a sierra program into MLIR and then lowers to LLVM.
    /// Returns the corresponding NativeModule struct.
    ///
    /// If `ignore_debug_names` is true then debug names will not be added to function names.
    /// Mainly useful for the ContractExecutor.
    pub fn compile(
        &'_ self,
        program: &Program,
        ignore_debug_names: bool,
        gas_metadata_config: Option<MetadataComputationConfig>,
        stats: Option<&mut Statistics>,
    ) -> Result<NativeModule<'_>, Error> {
        let target_triple = target::TARGET_TRIPLE;

        let module_region = Region::new();
        module_region.append_block(Block::new(&[]));

        let data_layout_ret = target::DATA_LAYOUT;

        let di_unit_id = unsafe {
            let id = StringAttribute::new(&self.context, "compile_unit_id").to_raw();
            mlirDisctinctAttrCreate(id)
        };

        let op = OperationBuilder::new(
            "builtin.module",
            Location::fused(
                &self.context,
                &[Location::new(&self.context, "program.sierra", 0, 0)],
                {
                    let file_attr = unsafe {
                        Attribute::from_raw(mlirLLVMDIFileAttrGet(
                            self.context.to_raw(),
                            StringAttribute::new(&self.context, "program.sierra").to_raw(),
                            StringAttribute::new(&self.context, "").to_raw(),
                        ))
                    };
                    unsafe {
                        let di_unit = mlirLLVMDICompileUnitAttrGet(
                            self.context.to_raw(),
                            di_unit_id,
                            0x1c, // rust
                            file_attr.to_raw(),
                            StringAttribute::new(&self.context, "cairo-native").to_raw(),
                            false,
                            MlirLLVMDIEmissionKind_MlirLLVMDIEmissionKindFull,
                            MlirLLVMDINameTableKind_MlirLLVMDINameTableKindDefault,
                        );

                        let context = &self.context;

                        let di_module = mlirLLVMDIModuleAttrGet(
                            context.to_raw(),
                            file_attr.to_raw(),
                            di_unit,
                            StringAttribute::new(context, "LLVMDialectModule").to_raw(),
                            StringAttribute::new(context, "").to_raw(),
                            StringAttribute::new(context, "").to_raw(),
                            StringAttribute::new(context, "").to_raw(),
                            0,
                            false,
                        );

                        Attribute::from_raw(di_module)
                    }
                },
            ),
        )
        .add_attributes(&[
            (
                Identifier::new(&self.context, "llvm.target_triple"),
                StringAttribute::new(&self.context, target_triple).into(),
            ),
            (
                Identifier::new(&self.context, "llvm.data_layout"),
                StringAttribute::new(&self.context, data_layout_ret).into(),
            ),
        ])
        .add_regions([module_region])
        .build()?;

        native_assert!(op.verify(), "module operation should be valid");

        let mut module = Module::from_operation(op)
            .to_native_assert_error("value should be module operation")?;

        let mut metadata = MetadataStorage::new();
        // Make the runtime library available.
        metadata.insert(RuntimeBindingsMeta::default());
        // We assume that GasMetadata will be always present when the program uses the gas builtin.
        let gas_metadata = GasMetadata::new(
            program,
            &ProgramRegistryInfo::new(program)?,
            gas_metadata_config,
        )?;
        // Unwrapping here is not necessary since the insertion will only fail if there was
        // already some metadata of the same type.
        metadata.insert(gas_metadata);

        #[cfg(feature = "with-libfunc-profiling")]
        metadata.insert(cairo_native::metadata::profiler::ProfilerMeta::new());

        // Create the Sierra program registry
        let registry = ProgramRegistry::<CoreType, CoreLibfunc>::new(program)?;

        let pre_sierra_to_mlir_instant = Instant::now();
        cairo_native::compile(
            &self.context,
            &module,
            program,
            &registry,
            &mut metadata,
            unsafe { Attribute::from_raw(di_unit_id) },
            ignore_debug_names,
            clone_option_mut!(stats),
        )?;
        let sierra_to_mlir_time = pre_sierra_to_mlir_instant.elapsed().as_millis();
        if let Some(&mut ref mut stats) = stats {
            stats.compilation_sierra_to_mlir_time_ms = Some(sierra_to_mlir_time);
        }

        if let Ok(x) = std::env::var("NATIVE_DEBUG_DUMP") {
            if x == "1" || x == "true" {
                std::fs::write("dump-prepass.mlir", module.as_operation().to_string())?;
                std::fs::write(
                    "dump-prepass-debug-valid.mlir",
                    module.as_operation().to_string_with_flags(
                        OperationPrintingFlags::new().enable_debug_info(true, false),
                    )?,
                )?;
                std::fs::write(
                    "dump-prepass-debug-pretty.mlir",
                    module.as_operation().to_string_with_flags(
                        OperationPrintingFlags::new().enable_debug_info(true, false),
                    )?,
                )?;
            }
        }

        if let Some(&mut ref mut stats) = stats {
            let mut operations = 0;
            walk_mlir_operations(module.as_operation(), &mut |_| operations += 1);
            stats.mlir_operation_count = Some(operations)
        }

        let pre_mlir_passes_instant = Instant::now();
        run_pass_manager(&self.context, &mut module)?;
        let mlir_passes_time = pre_mlir_passes_instant.elapsed().as_millis();
        if let Some(&mut ref mut stats) = stats {
            stats.compilation_mlir_passes_time_ms = Some(mlir_passes_time);
        }

        if let Ok(x) = std::env::var("NATIVE_DEBUG_DUMP") {
            if x == "1" || x == "true" {
                std::fs::write("dump.mlir", module.as_operation().to_string())?;
                std::fs::write(
                    "dump-debug-pretty.mlir",
                    module.as_operation().to_string_with_flags(
                        OperationPrintingFlags::new().enable_debug_info(true, false),
                    )?,
                )?;
                std::fs::write(
                    "dump-debug.mlir",
                    module.as_operation().to_string_with_flags(
                        OperationPrintingFlags::new().enable_debug_info(true, false),
                    )?,
                )?;
            }
        }

        Ok(NativeModule::new(module, registry, metadata))
    }
}

/// Initialize an MLIR context.
pub fn initialize_mlir() -> Context {
    let context = Context::new();
    context.append_dialect_registry(&{
        let registry = DialectRegistry::new();
        register_all_dialects(&registry);
        registry
    });
    context.load_all_available_dialects();
    register_all_passes();
    register_all_llvm_translations(&context);
    context
}

#[derive(Clone)]
pub enum DisassembleMode {
    All,
    Function(String),
    Entry(String),
    Globals,
}

#[derive(Default, Clone)]
pub struct CodegenArgs {
    pub nvvm_options: Vec<NvvmOption>,
    pub override_libm: bool,
    pub use_constant_memory_space: bool,
    pub final_module_path: Option<PathBuf>,
    pub disassemble: Option<DisassembleMode>,
}

impl CodegenArgs {
    pub fn parse(args: &[String]) -> Result<Self, Error> {
        // TODO: replace this with a "proper" arg parser.
        let mut cg_args = Self::default();

        let mut skip_next = false;
        for (idx, arg) in args.iter().enumerate() {
            if skip_next {
                skip_next = false;
                continue;
            }

            if arg == "--override-libm" {
                cg_args.override_libm = true;
            } else if arg == "--use-constant-memory-space" {
                cg_args.use_constant_memory_space = true;
            } else if arg == "--final-module-path" {
                let path = match args.get(idx + 1) {
                    Some(p) => p,
                    None => {
                        return Err(Error::LLVMCompileError(
                            "--final-module-path requires a path argument".into(),
                        ));
                    }
                };
                cg_args.final_module_path = Some(PathBuf::from(path));
                skip_next = true;
            } else if arg == "--disassemble" {
                cg_args.disassemble = Some(DisassembleMode::All);
            } else if arg == "--disassemble-globals" {
                cg_args.disassemble = Some(DisassembleMode::Globals);
            } else if arg == "--disassemble-fn" {
                let func_name = match args.get(idx + 1) {
                    Some(name) => name.clone(),
                    None => {
                        return Err(Error::LLVMCompileError(
                            "--disassemble-fn requires a function name argument".into(),
                        ));
                    }
                };
                cg_args.disassemble = Some(DisassembleMode::Function(func_name));
                skip_next = true;
            } else if let Some(func) = arg.strip_prefix("--disassemble-fn=") {
                cg_args.disassemble = Some(DisassembleMode::Function(func.to_string()));
            } else if arg == "--disassemble-entry" {
                let entry_name = match args.get(idx + 1) {
                    Some(name) => name.clone(),
                    None => {
                        return Err(Error::LLVMCompileError(
                            "--disassemble-entry requires an entry name argument".into(),
                        ));
                    }
                };
                cg_args.disassemble = Some(DisassembleMode::Entry(entry_name));
                skip_next = true;
            } else if let Some(entry) = arg.strip_prefix("--disassemble-entry=") {
                cg_args.disassemble = Some(DisassembleMode::Entry(entry.to_string()));
            } else {
                // Do this only after all the other flags above have been tried.
                match NvvmOption::from_str(arg) {
                    Ok(flag) => cg_args.nvvm_options.push(flag),
                    Err(err) => return Err(Error::LLVMCompileError(err.to_string())),
                }
            }
        }

        Ok(cg_args)
    }
}

impl<'ll> Builder<'ll> {
    pub fn declare_fn(
        &self,
        name: &str,
        ty: &'ll Type,
    ) -> &'ll Value {
        let llfn = unsafe {
            llvm::get_or_insert_function(&*self.cx.llmod, name.as_ptr().cast(), name.len(), ty)
        };

        trace!("Declaring function `{}` with ty `{:?}`", name, ty);

        // TODO(RDambrosio016): we should probably still generate accurate calling conv for functions
        // just to make it easier to debug IR and/or make it more compatible with compiling using llvm
        llvm::SetUnnamedAddress(llfn, llvm::UnnamedAddr::Global);
        llfn
    }

    pub(crate) fn get_intrinsic(&self, key: &str) -> (&'ll Type, &'ll Value) {
        trace!("Retrieving intrinsic with name `{}`", key);
        if let Some(v) = self.intrinsics.borrow().get(key).cloned() {
            return v;
        }

        self.declare_intrinsic(key)
            .unwrap_or_else(|| panic!("unknown intrinsic '{}'", key))
    }

    pub(crate) fn insert_intrinsic(
        &self,
        name: &str,
        args: Option<&[&'ll Type]>,
        ret: &'ll Type,
    ) -> (&'ll Type, &'ll Value) {
        let fn_ty = if let Some(args) = args {
            self.type_func(args, ret)
        } else {
            self.type_variadic_func(&[], ret)
        };
        let f = self.declare_fn(name, fn_ty);
        llvm::SetUnnamedAddress(f, llvm::UnnamedAddr::No);
        self.intrinsics
            .borrow_mut()
            .insert(name.to_owned(), (fn_ty, f));
        (fn_ty, f)
    }
}
