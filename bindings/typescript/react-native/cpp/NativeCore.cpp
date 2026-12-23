#include "NativeCore.h"

#include <cmath>
#include <cstring>

#include "NativeCoreSupport.h"

namespace shimmer {

namespace {

constexpr double kTwoTo32 = 4294967296.0;
constexpr double kTwoTo63 = 9223372036854775808.0;

/// ToUint32, as a number passed to a WebAssembly i32 is taken.
uint32_t toUint32(double d) {
  if (!std::isfinite(d)) return 0;
  double m = std::fmod(std::trunc(d), kTwoTo32);
  if (m < 0) m += kTwoTo32;
  return static_cast<uint32_t>(m);
}

/// A buffer the runtime takes over, holding a copy of what the core returned.
template <typename T>
class CopiedBuffer : public jsi::MutableBuffer {
 public:
  CopiedBuffer(const T* data, size_t count) : values_(data, data + count) {}
  size_t size() const override { return values_.size() * sizeof(T); }
  uint8_t* data() override { return reinterpret_cast<uint8_t*>(values_.data()); }

 private:
  std::vector<T> values_;
};

template <typename T>
jsi::Value typedArray(jsi::Runtime& rt, const char* constructor, const T* data, size_t count) {
  jsi::Function make = rt.global().getPropertyAsFunction(rt, constructor);
  if (count == 0) return make.callAsConstructor(rt, 0);
  jsi::ArrayBuffer buffer(rt, std::make_shared<CopiedBuffer<T>>(data, count));
  return make.callAsConstructor(rt, buffer);
}

}  // namespace

const char* kindName(Kind kind) {
  switch (kind) {
    case Kind::Protocol:
      return "protocol";
    case Kind::Configuration:
      return "configuration";
    case Kind::SdDataFile:
      return "SD data file reader";
    case Kind::VerisenseMessages:
      return "Verisense messages";
    case Kind::VerisenseConfig:
      return "Verisense operational configuration";
    case Kind::VerisenseStream:
      return "Verisense data stream";
    case Kind::VerisenseFiles:
      return "Verisense files";
    case Kind::VerisenseBlock:
      return "Verisense data block";
    case Kind::If820Update:
      return "Bluetooth module update";
    case Kind::Dock:
      return "dock";
    case Kind::SmartDock:
      return "base";
    case Kind::SdSession:
      return "SD session";
    case Kind::FactoryTestReport:
      return "factory test report";
    case Kind::VerisenseSession:
      return "Verisense session";
    case Kind::VerisenseConnectRetry:
      return "Verisense connection's retries";
    case Kind::VerisenseDfu:
      return "Verisense firmware update";
    case Kind::VerisenseDfuAttempts:
      return "Verisense firmware update's attempts";
    case Kind::VerisenseCalibration:
      return "Verisense calibration blob";
    case Kind::FileRecords:
      return "file's records";
    case Kind::RecordedSensor:
      return "recorded sensor";
    case Kind::Reconnector:
      return "reconnect";
    case Kind::Span:
      return "Span";
    case Kind::Node:
      return "Node";
    case Kind::GqFile:
      return "GQ file";
    case Kind::NodeBackupPlan:
      return "node backup plan";
    case Kind::SlotFit:
      return "slot fit";
    case Kind::SpectrumSurvey:
      return "spectrum survey";
    case Kind::TrialPlan:
      return "trial plan";
    case Kind::PortProbe:
      return "port probe";
    case Kind::CalibrationCodec:
      return "calibration codec";
    case Kind::ClockDrift:
      return "clock-drift monitor";
  }
  return "handle";
}

// --- Arguments ---------------------------------------------------------------------------------

Args::Args(jsi::Runtime& rt, const char* fn, const jsi::Value* args, size_t count, size_t expected)
    : rt_(rt), fn_(fn), args_(args) {
  if (count != expected) {
    throw jsi::JSError(rt, std::string(fn) + " takes " + std::to_string(expected) +
                               (expected == 1 ? " argument, not " : " arguments, not ") + std::to_string(count));
  }
}

void Args::fail(size_t i, const std::string& wanted) const {
  throw jsi::JSError(rt_, std::string(fn_) + ": argument " + std::to_string(i + 1) + " is not " + wanted);
}

double Args::number(size_t i, const char* wanted) const {
  if (!args_[i].isNumber()) fail(i, wanted);
  return args_[i].getNumber();
}

uint32_t Args::u32(size_t i) const {
  if (args_[i].isBool()) return args_[i].getBool() ? 1 : 0;
  return toUint32(number(i, "a number"));
}

int32_t Args::i32(size_t i) const {
  return static_cast<int32_t>(u32(i));
}

uint64_t Args::u64(size_t i) const {
  return static_cast<uint64_t>(i64(i));
}

int64_t Args::i64(size_t i) const {
  double d = number(i, "a whole number");
  if (!std::isfinite(d) || std::trunc(d) != d || d >= kTwoTo63 || d < -kTwoTo63) fail(i, "a whole number");
  return static_cast<int64_t>(d);
}

double Args::f64(size_t i) const {
  return number(i, "a number");
}

std::string Args::text(size_t i) const {
  if (!args_[i].isString()) fail(i, "a string");
  return args_[i].getString(rt_).utf8(rt_);
}

uint32_t Args::handle(size_t i) const {
  double d = number(i, "a handle");
  if (!(d >= 0 && d < kTwoTo32) || std::trunc(d) != d) fail(i, "a handle");
  return static_cast<uint32_t>(d);
}

Bytes::Bytes(const Args& args, size_t i) {
  jsi::Runtime& rt = args.rt();
  const jsi::Value& value = args.at(i);
  if (!value.isObject()) args.fail(i, "a Uint8Array");
  jsi::Object view = value.getObject(rt);
  jsi::Value buffer = view.getProperty(rt, "buffer");
  jsi::Value offset = view.getProperty(rt, "byteOffset");
  jsi::Value length = view.getProperty(rt, "byteLength");
  if (!buffer.isObject() || !offset.isNumber() || !length.isNumber()) args.fail(i, "a Uint8Array");
  jsi::Object bufferObject = buffer.getObject(rt);
  if (!bufferObject.isArrayBuffer(rt)) args.fail(i, "a Uint8Array");
  jsi::ArrayBuffer arrayBuffer = bufferObject.getArrayBuffer(rt);
  size_t total = arrayBuffer.size(rt);
  double o = offset.getNumber();
  double n = length.getNumber();
  if (o < 0 || n < 0 || o + n > static_cast<double>(total) || n >= kTwoTo32) args.fail(i, "a Uint8Array inside its buffer");
  // An empty argument is a valid pointer still, as WasmCore passes one.
  static const uint8_t kEmpty = 0;
  data_ = n == 0 ? &kEmpty : arrayBuffer.data(rt) + static_cast<size_t>(o);
  size_ = static_cast<uint32_t>(n);
  buffer_.emplace(std::move(arrayBuffer));
}

Doubles::Doubles(const Args& args, size_t i, size_t count) {
  jsi::Runtime& rt = args.rt();
  const std::string wanted = std::to_string(count) + " numbers";
  const jsi::Value& value = args.at(i);
  if (!value.isObject()) args.fail(i, wanted);
  jsi::Object list = value.getObject(rt);
  jsi::Value length = list.getProperty(rt, "length");
  if (!length.isNumber() || length.getNumber() != static_cast<double>(count)) args.fail(i, wanted);
  values_.reserve(count);
  for (size_t k = 0; k < count; k++) {
    jsi::Value v = list.getProperty(rt, jsi::PropNameID::forUtf8(rt, std::to_string(k)));
    if (!v.isNumber()) args.fail(i, wanted);
    values_.push_back(v.getNumber());
  }
}

// --- Results -----------------------------------------------------------------------------------

jsi::Value text(jsi::Runtime& rt, const char* utf8) {
  if (utf8 == nullptr) return jsi::Value::null();
  return jsi::String::createFromUtf8(rt, reinterpret_cast<const uint8_t*>(utf8), std::strlen(utf8));
}

jsi::Value bytes(jsi::Runtime& rt, const uint8_t* data, uint32_t len) {
  if (data == nullptr) return jsi::Value::null();
  return typedArray(rt, "Uint8Array", data, len);
}

jsi::Value doubles(jsi::Runtime& rt, const double* data, uint32_t count) {
  return typedArray(rt, "Float64Array", data, data == nullptr ? 0 : count);
}

jsi::Value pair(jsi::Runtime& rt, int32_t code, int64_t value) {
  jsi::Array result(rt, 2);
  result.setValueAtIndex(rt, 0, static_cast<double>(code));
  result.setValueAtIndex(rt, 1, static_cast<double>(value));
  return jsi::Value(std::move(result));
}

// --- Handles -----------------------------------------------------------------------------------

Handles::~Handles() {
  for (const auto& [id, entry] : entries_) {
    if (entry.lender == 0) freeOwned(entry.kind, entry.ptr);
  }
}

uint32_t Handles::add(Kind kind, void* ptr, uint32_t lender) {
  while (next_ == 0 || entries_.count(next_) != 0) next_++;
  uint32_t id = next_++;
  entries_.emplace(id, Entry{kind, ptr, lender});
  return id;
}

jsi::Value Handles::own(Kind kind, void* ptr) {
  if (ptr == nullptr) return number(0);
  return number(add(kind, ptr, 0));
}

jsi::Value Handles::lend(Kind kind, void* ptr, uint32_t lender, bool onlyOne) {
  auto found = lent_.find(lender);
  if (found != lent_.end()) {
    for (uint32_t id : found->second) {
      if (entries_.at(id).ptr == ptr) return number(id);
    }
  }
  if (onlyOne) endLent(lender);
  if (ptr == nullptr) return number(0);
  uint32_t id = add(kind, ptr, lender);
  lent_[lender].push_back(id);
  return number(id);
}

void* Handles::get(const Args& args, size_t i, Kind kind) const {
  uint32_t id = args.handle(i);
  if (id == 0) return nullptr;
  auto found = entries_.find(id);
  if (found == entries_.end()) {
    throw jsi::JSError(args.rt(), std::string(args.fn()) + ": handle " + std::to_string(id) +
                                      " is not open (freed, or never made by this core)");
  }
  if (found->second.kind != kind) {
    throw jsi::JSError(args.rt(), std::string(args.fn()) + ": handle " + std::to_string(id) + " is a " +
                                      kindName(found->second.kind) + ", not a " + kindName(kind));
  }
  return found->second.ptr;
}

void Handles::remove(uint32_t id) {
  if (id == 0) return;
  endLent(id);
  entries_.erase(id);
}

void Handles::endLent(uint32_t lender) {
  auto found = lent_.find(lender);
  if (found == lent_.end()) return;
  for (uint32_t id : found->second) entries_.erase(id);
  lent_.erase(found);
}

// --- The core ----------------------------------------------------------------------------------

jsi::Object makeCore(jsi::Runtime& rt) {
  auto handles = std::make_shared<Handles>();
  jsi::Object core(rt);
  for (size_t i = 0; i < kCoreFunctionCount; i++) {
    const CoreFunction& f = kCoreFunctions[i];
    auto call = f.call;
    core.setProperty(
        rt, f.name,
        jsi::Function::createFromHostFunction(
            rt, jsi::PropNameID::forAscii(rt, f.name), f.argc,
            [handles, call](jsi::Runtime& rt, const jsi::Value&, const jsi::Value* args, size_t count) {
              return call(rt, *handles, args, count);
            }));
  }
  return core;
}

}  // namespace shimmer
