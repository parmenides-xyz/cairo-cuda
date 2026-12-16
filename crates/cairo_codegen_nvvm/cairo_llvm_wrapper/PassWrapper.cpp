// Copyright 2013 The Rust Project Developers. See the COPYRIGHT
// file at the top-level directory of this distribution and at
// http://rust-lang.org/COPYRIGHT.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

#include <stdio.h>

#include <vector>
#include <set>
#include <optional>
#include <string>

#include "rustllvm.h"

#include "llvm/Analysis/TargetLibraryInfo.h"
#include "llvm/Analysis/TargetTransformInfo.h"
#include "llvm/IR/AutoUpgrade.h"
#include "llvm/IR/AssemblyAnnotationWriter.h"
#include "llvm/Support/CBindingWrapping.h"
#include "llvm/Support/FileSystem.h"
#if LLVM_VERSION_MAJOR >= 19
#include "llvm/Transforms/IPO/Internalize.h"
#endif
#if LLVM_VERSION_MAJOR >= 19
#include "llvm/TargetParser/Host.h"
#else
#include "llvm/Support/Host.h"
#endif
#include "llvm/Target/TargetMachine.h"
#if LLVM_VERSION_MAJOR < 19
#include "llvm/Transforms/IPO/PassManagerBuilder.h"
#endif

#if LLVM_VERSION_GE(6, 0)
#include "llvm/CodeGen/TargetSubtargetInfo.h"
#include "llvm/IR/IntrinsicInst.h"
#else
#include "llvm/Target/TargetSubtargetInfo.h"
#endif

#if LLVM_VERSION_GE(4, 0)
#include "llvm/Transforms/IPO/AlwaysInliner.h"
#include "llvm/Transforms/IPO/FunctionImport.h"
#include "llvm/Transforms/Utils/FunctionImportUtils.h"
#include "llvm/LTO/LTO.h"
#if LLVM_VERSION_LE(4, 0)
#include "llvm/Object/ModuleSummaryIndexObjectFile.h"
#endif
#endif

#if LLVM_VERSION_MAJOR < 19
#include "llvm-c/Transforms/PassManagerBuilder.h"
#else
typedef struct LLVMOpaquePassManagerBuilder *LLVMPassManagerBuilderRef;
#endif

#if LLVM_VERSION_GE(4, 0)
#define PGO_AVAILABLE
#endif

using namespace llvm;
using namespace llvm::legacy;

extern cl::opt<bool> EnableARMEHABI;

typedef struct LLVMOpaquePass *LLVMPassRef;
typedef struct LLVMOpaqueTargetMachine *LLVMTargetMachineRef;

DEFINE_STDCXX_CONVERSION_FUNCTIONS(Pass, LLVMPassRef)
DEFINE_STDCXX_CONVERSION_FUNCTIONS(TargetMachine, LLVMTargetMachineRef)
#if LLVM_VERSION_MAJOR < 19
DEFINE_STDCXX_CONVERSION_FUNCTIONS(PassManagerBuilder,
                                   LLVMPassManagerBuilderRef)
#else
struct LLVMOpaquePassManagerBuilder
{
  unsigned OptLevel = 0;
  unsigned SizeLevel = 0;
  bool MergeFunctions = false;
  bool SLPVectorize = false;
  bool LoopVectorize = false;
  bool PrepareForThinLTO = false;
  bool DisableUnrollLoops = false;
  bool DisableSimplifyLibCalls = false;
  bool UseAlwaysInline = false;
  bool AddLifetimes = false;
  int InlinerThreshold = -1;
  std::string TargetTriple;
};

static LLVMOpaquePassManagerBuilder *unwrap(LLVMPassManagerBuilderRef PMB)
{
  return PMB;
}

extern "C" LLVMPassManagerBuilderRef LLVMPassManagerBuilderCreate()
{
  return new LLVMOpaquePassManagerBuilder();
}

extern "C" void LLVMPassManagerBuilderDispose(LLVMPassManagerBuilderRef PMB)
{
  delete unwrap(PMB);
}

extern "C" void LLVMPassManagerBuilderSetSizeLevel(LLVMPassManagerBuilderRef PMB,
                                                   unsigned Value)
{
  unwrap(PMB)->SizeLevel = Value;
}

extern "C" void LLVMPassManagerBuilderSetDisableUnrollLoops(
    LLVMPassManagerBuilderRef PMB,
    LLVMBool Value)
{
  unwrap(PMB)->DisableUnrollLoops = Value;
}

extern "C" void LLVMPassManagerBuilderUseInlinerWithThreshold(
    LLVMPassManagerBuilderRef PMB,
    unsigned Threshold)
{
  auto *Builder = unwrap(PMB);
  Builder->UseAlwaysInline = false;
  Builder->AddLifetimes = false;
  Builder->InlinerThreshold = Threshold;
}

extern "C" void LLVMPassManagerBuilderPopulateModulePassManager(
    LLVMPassManagerBuilderRef PMB,
    LLVMPassManagerRef PMR)
{
  auto *Builder = unwrap(PMB);
  PassManagerBase *PM = unwrap(PMR);

  if (!Builder->TargetTriple.empty())
  {
    Triple TargetTriple(Builder->TargetTriple);
    TargetLibraryInfoImpl TLII(TargetTriple);
    if (Builder->DisableSimplifyLibCalls)
      TLII.disableAllFunctions();
    PM->add(new TargetLibraryInfoWrapperPass(TLII));
  }

  if (Builder->UseAlwaysInline)
    PM->add(createAlwaysInlinerLegacyPass(Builder->AddLifetimes));
}

extern "C" void LLVMPassManagerBuilderPopulateFunctionPassManager(
    LLVMPassManagerBuilderRef,
    LLVMPassManagerRef)
{
}

extern "C" void LLVMPassManagerBuilderPopulateLTOPassManager(
    LLVMPassManagerBuilderRef,
    LLVMPassManagerRef,
    LLVMBool,
    LLVMBool)
{
}
#endif

extern "C" void LLVMInitializePasses()
{
#if LLVM_VERSION_MAJOR >= 19
  // LLVM 21's pass pipeline is driven through PassBuilder, so the legacy
  // registry initialization hooks are not needed here.
#else
  PassRegistry &Registry = *PassRegistry::getPassRegistry();
  initializeCore(Registry);
  initializeCodeGen(Registry);
  initializeScalarOpts(Registry);
  initializeVectorization(Registry);
  initializeIPO(Registry);
  initializeAnalysis(Registry);
  initializeTransformUtils(Registry);
  initializeInstCombine(Registry);
  initializeInstrumentation(Registry);
  initializeTarget(Registry);
#endif
}

enum class LLVMCairoPassKind
{
  Other,
  Function,
  Module,
};

static LLVMCairoPassKind toRust(PassKind Kind)
{
  switch (Kind)
  {
  case PT_Function:
    return LLVMCairoPassKind::Function;
  case PT_Module:
    return LLVMCairoPassKind::Module;
  default:
    return LLVMCairoPassKind::Other;
  }
}

extern "C" LLVMPassRef LLVMCairoFindAndCreatePass(const char *PassName, size_t PassNameLen)
{
  StringRef SR(PassName, PassNameLen);
  PassRegistry *PR = PassRegistry::getPassRegistry();

  const PassInfo *PI = PR->getPassInfo(SR);
  if (PI)
  {
    return wrap(PI->createPass());
  }
  return nullptr;
}

extern "C" LLVMCairoPassKind LLVMCairoPassKind(LLVMPassRef RustPass)
{
  assert(RustPass);
  Pass *Pass = unwrap(RustPass);
  return toRust(Pass->getPassKind());
}

extern "C" void LLVMCairoAddPass(LLVMPassManagerRef PMR, LLVMPassRef RustPass)
{
  assert(RustPass);
  Pass *Pass = unwrap(RustPass);
  PassManagerBase *PMB = unwrap(PMR);
  PMB->add(Pass);
}

extern "C" bool LLVMCairoPassManagerBuilderPopulateThinLTOPassManager(
    LLVMPassManagerBuilderRef PMBR,
    LLVMPassManagerRef PMR)
{
#if LLVM_VERSION_MAJOR >= 19
  (void)PMBR;
  (void)PMR;
  return false;
#elif LLVM_VERSION_GE(4, 0)
  unwrap(PMBR)->populateThinLTOPassManager(*unwrap(PMR));
  return true;
#else
  return false;
#endif
}

#ifdef LLVM_COMPONENT_X86
#define SUBTARGET_X86 SUBTARGET(X86)
#else
#define SUBTARGET_X86
#endif

#ifdef LLVM_COMPONENT_ARM
#define SUBTARGET_ARM SUBTARGET(ARM)
#else
#define SUBTARGET_ARM
#endif

#ifdef LLVM_COMPONENT_AARCH64
#define SUBTARGET_AARCH64 SUBTARGET(AArch64)
#else
#define SUBTARGET_AARCH64
#endif

#ifdef LLVM_COMPONENT_MIPS
#define SUBTARGET_MIPS SUBTARGET(Mips)
#else
#define SUBTARGET_MIPS
#endif

#ifdef LLVM_COMPONENT_POWERPC
#define SUBTARGET_PPC SUBTARGET(PPC)
#else
#define SUBTARGET_PPC
#endif

#ifdef LLVM_COMPONENT_SYSTEMZ
#define SUBTARGET_SYSTEMZ SUBTARGET(SystemZ)
#else
#define SUBTARGET_SYSTEMZ
#endif

#ifdef LLVM_COMPONENT_MSP430
#define SUBTARGET_MSP430 SUBTARGET(MSP430)
#else
#define SUBTARGET_MSP430
#endif

#ifdef LLVM_COMPONENT_SPARC
#define SUBTARGET_SPARC SUBTARGET(Sparc)
#else
#define SUBTARGET_SPARC
#endif

#ifdef LLVM_COMPONENT_HEXAGON
#define SUBTARGET_HEXAGON SUBTARGET(Hexagon)
#else
#define SUBTARGET_HEXAGON
#endif

#define GEN_SUBTARGETS \
  SUBTARGET_X86        \
  SUBTARGET_ARM        \
  SUBTARGET_AARCH64    \
  SUBTARGET_MIPS       \
  SUBTARGET_PPC        \
  SUBTARGET_SYSTEMZ    \
  SUBTARGET_MSP430     \
  SUBTARGET_SPARC      \
  SUBTARGET_HEXAGON

#define SUBTARGET(x)                                \
  namespace llvm                                    \
  {                                                 \
    extern const SubtargetFeatureKV x##FeatureKV[]; \
    extern const SubtargetFeatureKV x##SubTypeKV[]; \
  }

GEN_SUBTARGETS
#undef SUBTARGET

