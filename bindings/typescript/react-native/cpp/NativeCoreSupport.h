// What the generated functions (NativeCoreFunctions.cpp) are written in: the handle table, and the
// conversions between JavaScript values and the C ABI's arguments and results, each as WasmCore
// (bindings/typescript/src/wasm.ts) makes it, so that the classes above see the same values.
#pragma once

#include <jsi/jsi.h>

#include <cstddef>
#include <cstdint>
#include <memory>
#include <optional>
#include <string>
#include <unordered_map>
#include <vector>

#include "shimmer_host_core.h"

namespace shimmer {

namespace jsi = facebook::jsi;

/// What a handle is: one of the C ABI's opaque types.
enum class Kind : uint8_t {
  Protocol,
  Configuration,
  SdDataFile,
  VerisenseMessages,
  VerisenseConfig,
  VerisenseStream,
  VerisenseFiles,
  VerisenseBlock,
  If820Update,
  Dock,
  SmartDock,
  SdSession,
  FactoryTestReport,
  VerisenseSession,
  VerisenseConnectRetry,
  VerisenseDfu,
  VerisenseDfuAttempts,
  VerisenseCalibration,
  FileRecords,
  RecordedSensor,
  Reconnector,
  Span,
  Node,
  GqFile,
  NodeBackupPlan,
  SlotFit,
  SpectrumSurvey,
  TrialPlan,
  PortProbe,
  CalibrationCodec,
  ClockDrift,
};

const char* kindName(Kind kind);

/// One call's arguments, read as the C function takes them; what is wrong with one throws a JSError
/// naming the function and the argument.
class Args {
 public:
  Args(jsi::Runtime& rt, const char* fn, const jsi::Value* args, size_t count, size_t expected);

  jsi::Runtime& rt() const { return rt_; }
  const char* fn() const { return fn_; }
  const jsi::Value& at(size_t i) const { return args_[i]; }
  [[noreturn]] void fail(size_t i, const std::string& wanted) const;

  /// A number as WebAssembly takes an i32 (a boolean as 1 or 0).
  uint32_t u32(size_t i) const;
  int32_t i32(size_t i) const;
  /// A whole number, as BigInt() takes it for a 64-bit argument.
  uint64_t u64(size_t i) const;
  int64_t i64(size_t i) const;
  double f64(size_t i) const;
  /// A string, as UTF-8.
  std::string text(size_t i) const;
  /// A handle: a whole number from 0 (none) to 2^32 - 1.
  uint32_t handle(size_t i) const;

 private:
  double number(size_t i, const char* wanted) const;

  jsi::Runtime& rt_;
  const char* fn_;
  const jsi::Value* args_;
};

/// A Uint8Array argument's bytes, in place, for as long as this lives.
class Bytes {
 public:
  Bytes(const Args& args, size_t i);
  const uint8_t* data() const { return data_; }
  uint32_t size() const { return size_; }

 private:
  std::optional<jsi::ArrayBuffer> buffer_;
  const uint8_t* data_ = nullptr;
  uint32_t size_ = 0;
};

/// An array-like argument of exactly `count` numbers, copied.
class Doubles {
 public:
  Doubles(const Args& args, size_t i, size_t count);
  const double* data() const { return values_.data(); }

 private:
  std::vector<double> values_;
};

/// The handles one `Core` has made. A handle is owned (made by a `*_new`, freed by its `*_free`) or
/// lent by another (a Verisense stream's or files' data block), and a lent one goes when its lender
/// changes what it lends or is freed.
class Handles {
 public:
  Handles() = default;
  Handles(const Handles&) = delete;
  Handles& operator=(const Handles&) = delete;
  /// Frees what is still owned: the runtime has let go of the core.
  ~Handles();

  /// 0 for NULL.
  jsi::Value own(Kind kind, void* ptr);
  /// `ptr`, lent by `lender`: the same handle while it lends the same pointer. With `onlyOne`, the
  /// lender lends one thing at a time, and a new pointer ends the handle to the last.
  jsi::Value lend(Kind kind, void* ptr, uint32_t lender, bool onlyOne);
  /// The pointer for argument `i`, which must be a handle of `kind` that is open, or 0 for NULL.
  void* get(const Args& args, size_t i, Kind kind) const;
  /// After its `*_free`: the handle, and every handle it lent.
  void remove(uint32_t id);
  /// Before a call that may change what `lender` lends.
  void endLent(uint32_t lender);

 private:
  struct Entry {
    Kind kind;
    void* ptr;
    uint32_t lender;  // 0: owned
  };
  uint32_t add(Kind kind, void* ptr, uint32_t lender);

  std::unordered_map<uint32_t, Entry> entries_;
  std::unordered_map<uint32_t, std::vector<uint32_t>> lent_;
  uint32_t next_ = 1;
};

template <typename T>
jsi::Value number(T value) {
  return jsi::Value(static_cast<double>(value));
}
/// A copy of the string, or null for NULL.
jsi::Value text(jsi::Runtime& rt, const char* utf8);
/// A Uint8Array copy of the bytes, or null for NULL.
jsi::Value bytes(jsi::Runtime& rt, const uint8_t* data, uint32_t len);
/// A Float64Array copy of the doubles; empty for NULL.
jsi::Value doubles(jsi::Runtime& rt, const double* data, uint32_t count);
/// [code, value], for a C function that returns a code and writes an int64_t out.
jsi::Value pair(jsi::Runtime& rt, int32_t code, int64_t value);

/// One out-parameter as a value: a number, or a string (null for NULL).
inline jsi::Value output(jsi::Runtime&, int32_t value) { return number(value); }
inline jsi::Value output(jsi::Runtime&, double value) { return number(value); }
inline jsi::Value output(jsi::Runtime& rt, const char* value) { return text(rt, value); }
/// [code, out...], for a C function that returns a code and writes int32_t, double or string outs.
template <typename... Out>
jsi::Value outputs(jsi::Runtime& rt, int32_t code, Out... values) {
  jsi::Array result(rt, 1 + sizeof...(values));
  size_t i = 0;
  result.setValueAtIndex(rt, i++, jsi::Value(static_cast<double>(code)));
  (result.setValueAtIndex(rt, i++, output(rt, values)), ...);
  return jsi::Value(std::move(result));
}

/// One function of the `Core`.
struct CoreFunction {
  const char* name;
  unsigned argc;
  jsi::Value (*call)(jsi::Runtime& rt, Handles& handles, const jsi::Value* args, size_t count);
};

// Generated (NativeCoreFunctions.cpp).
extern const CoreFunction kCoreFunctions[];
extern const size_t kCoreFunctionCount;
/// Calls the C ABI's `*_free` for an owned handle of `kind`.
void freeOwned(Kind kind, void* ptr);

}  // namespace shimmer
