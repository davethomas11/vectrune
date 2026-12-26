"use strict";
var __RunePixel3DRuntime = (() => {
  var __defProp = Object.defineProperty;
  var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
  var __getOwnPropNames = Object.getOwnPropertyNames;
  var __hasOwnProp = Object.prototype.hasOwnProperty;
  var __defNormalProp = (obj, key2, value) => key2 in obj ? __defProp(obj, key2, { enumerable: true, configurable: true, writable: true, value }) : obj[key2] = value;
  var __esm = (fn, res, err) => function __init() {
    if (err) throw err[0];
    try {
      return fn && (res = (0, fn[__getOwnPropNames(fn)[0]])(fn = 0)), res;
    } catch (e) {
      throw err = [e], e;
    }
  };
  var __export = (target, all) => {
    for (var name2 in all)
      __defProp(target, name2, { get: all[name2], enumerable: true });
  };
  var __copyProps = (to, from, except, desc) => {
    if (from && typeof from === "object" || typeof from === "function") {
      for (let key2 of __getOwnPropNames(from))
        if (!__hasOwnProp.call(to, key2) && key2 !== except)
          __defProp(to, key2, { get: () => from[key2], enumerable: !(desc = __getOwnPropDesc(from, key2)) || desc.enumerable });
    }
    return to;
  };
  var __toCommonJS = (mod) => __copyProps(__defProp({}, "__esModule", { value: true }), mod);
  var __publicField = (obj, key2, value) => __defNormalProp(obj, typeof key2 !== "symbol" ? key2 + "" : key2, value);

  // node_modules/@msgpack/msgpack/dist.esm/utils/utf8.mjs
  function utf8Count(str) {
    const strLength = str.length;
    let byteLength = 0;
    let pos = 0;
    while (pos < strLength) {
      let value = str.charCodeAt(pos++);
      if ((value & 4294967168) === 0) {
        byteLength++;
        continue;
      } else if ((value & 4294965248) === 0) {
        byteLength += 2;
      } else {
        if (value >= 55296 && value <= 56319) {
          if (pos < strLength) {
            const extra = str.charCodeAt(pos);
            if ((extra & 64512) === 56320) {
              ++pos;
              value = ((value & 1023) << 10) + (extra & 1023) + 65536;
            }
          }
        }
        if ((value & 4294901760) === 0) {
          byteLength += 3;
        } else {
          byteLength += 4;
        }
      }
    }
    return byteLength;
  }
  function utf8EncodeJs(str, output, outputOffset) {
    const strLength = str.length;
    let offset = outputOffset;
    let pos = 0;
    while (pos < strLength) {
      let value = str.charCodeAt(pos++);
      if ((value & 4294967168) === 0) {
        output[offset++] = value;
        continue;
      } else if ((value & 4294965248) === 0) {
        output[offset++] = value >> 6 & 31 | 192;
      } else {
        if (value >= 55296 && value <= 56319) {
          if (pos < strLength) {
            const extra = str.charCodeAt(pos);
            if ((extra & 64512) === 56320) {
              ++pos;
              value = ((value & 1023) << 10) + (extra & 1023) + 65536;
            }
          }
        }
        if ((value & 4294901760) === 0) {
          output[offset++] = value >> 12 & 15 | 224;
          output[offset++] = value >> 6 & 63 | 128;
        } else {
          output[offset++] = value >> 18 & 7 | 240;
          output[offset++] = value >> 12 & 63 | 128;
          output[offset++] = value >> 6 & 63 | 128;
        }
      }
      output[offset++] = value & 63 | 128;
    }
  }
  function utf8EncodeTE(str, output, outputOffset) {
    sharedTextEncoder.encodeInto(str, output.subarray(outputOffset));
  }
  function utf8Encode(str, output, outputOffset) {
    if (str.length > TEXT_ENCODER_THRESHOLD) {
      utf8EncodeTE(str, output, outputOffset);
    } else {
      utf8EncodeJs(str, output, outputOffset);
    }
  }
  function utf8DecodeJs(bytes, inputOffset, byteLength) {
    let offset = inputOffset;
    const end = offset + byteLength;
    const units = [];
    let result = "";
    while (offset < end) {
      const byte1 = bytes[offset++];
      if ((byte1 & 128) === 0) {
        units.push(byte1);
      } else if ((byte1 & 224) === 192) {
        const byte2 = bytes[offset++] & 63;
        units.push((byte1 & 31) << 6 | byte2);
      } else if ((byte1 & 240) === 224) {
        const byte2 = bytes[offset++] & 63;
        const byte3 = bytes[offset++] & 63;
        units.push((byte1 & 31) << 12 | byte2 << 6 | byte3);
      } else if ((byte1 & 248) === 240) {
        const byte2 = bytes[offset++] & 63;
        const byte3 = bytes[offset++] & 63;
        const byte4 = bytes[offset++] & 63;
        let unit = (byte1 & 7) << 18 | byte2 << 12 | byte3 << 6 | byte4;
        if (unit > 65535) {
          unit -= 65536;
          units.push(unit >>> 10 & 1023 | 55296);
          unit = 56320 | unit & 1023;
        }
        units.push(unit);
      } else {
        units.push(byte1);
      }
      if (units.length >= CHUNK_SIZE) {
        result += String.fromCharCode(...units);
        units.length = 0;
      }
    }
    if (units.length > 0) {
      result += String.fromCharCode(...units);
    }
    return result;
  }
  function utf8DecodeTD(bytes, inputOffset, byteLength) {
    const stringBytes = bytes.subarray(inputOffset, inputOffset + byteLength);
    return sharedTextDecoder.decode(stringBytes);
  }
  function utf8Decode(bytes, inputOffset, byteLength) {
    if (byteLength > TEXT_DECODER_THRESHOLD) {
      return utf8DecodeTD(bytes, inputOffset, byteLength);
    } else {
      return utf8DecodeJs(bytes, inputOffset, byteLength);
    }
  }
  var sharedTextEncoder, TEXT_ENCODER_THRESHOLD, CHUNK_SIZE, sharedTextDecoder, TEXT_DECODER_THRESHOLD;
  var init_utf8 = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/utils/utf8.mjs"() {
      sharedTextEncoder = new TextEncoder();
      TEXT_ENCODER_THRESHOLD = 50;
      CHUNK_SIZE = 4096;
      sharedTextDecoder = new TextDecoder();
      TEXT_DECODER_THRESHOLD = 200;
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/ExtData.mjs
  var ExtData;
  var init_ExtData = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/ExtData.mjs"() {
      ExtData = class {
        constructor(type, data) {
          __publicField(this, "type");
          __publicField(this, "data");
          this.type = type;
          this.data = data;
        }
      };
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/DecodeError.mjs
  var DecodeError;
  var init_DecodeError = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/DecodeError.mjs"() {
      DecodeError = class _DecodeError extends Error {
        constructor(message) {
          super(message);
          const proto = Object.create(_DecodeError.prototype);
          Object.setPrototypeOf(this, proto);
          Object.defineProperty(this, "name", {
            configurable: true,
            enumerable: false,
            value: _DecodeError.name
          });
        }
      };
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/utils/int.mjs
  function setUint64(view, offset, value) {
    const high = value / 4294967296;
    const low = value;
    view.setUint32(offset, high);
    view.setUint32(offset + 4, low);
  }
  function setInt64(view, offset, value) {
    const high = Math.floor(value / 4294967296);
    const low = value;
    view.setUint32(offset, high);
    view.setUint32(offset + 4, low);
  }
  function getInt64(view, offset) {
    const high = view.getInt32(offset);
    const low = view.getUint32(offset + 4);
    return high * 4294967296 + low;
  }
  function getUint64(view, offset) {
    const high = view.getUint32(offset);
    const low = view.getUint32(offset + 4);
    return high * 4294967296 + low;
  }
  var UINT32_MAX;
  var init_int = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/utils/int.mjs"() {
      UINT32_MAX = 4294967295;
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/timestamp.mjs
  function encodeTimeSpecToTimestamp({ sec, nsec }) {
    if (sec >= 0 && nsec >= 0 && sec <= TIMESTAMP64_MAX_SEC) {
      if (nsec === 0 && sec <= TIMESTAMP32_MAX_SEC) {
        const rv = new Uint8Array(4);
        const view = new DataView(rv.buffer);
        view.setUint32(0, sec);
        return rv;
      } else {
        const secHigh = sec / 4294967296;
        const secLow = sec & 4294967295;
        const rv = new Uint8Array(8);
        const view = new DataView(rv.buffer);
        view.setUint32(0, nsec << 2 | secHigh & 3);
        view.setUint32(4, secLow);
        return rv;
      }
    } else {
      const rv = new Uint8Array(12);
      const view = new DataView(rv.buffer);
      view.setUint32(0, nsec);
      setInt64(view, 4, sec);
      return rv;
    }
  }
  function encodeDateToTimeSpec(date) {
    const msec = date.getTime();
    const sec = Math.floor(msec / 1e3);
    const nsec = (msec - sec * 1e3) * 1e6;
    const nsecInSec = Math.floor(nsec / 1e9);
    return {
      sec: sec + nsecInSec,
      nsec: nsec - nsecInSec * 1e9
    };
  }
  function encodeTimestampExtension(object) {
    if (object instanceof Date) {
      const timeSpec = encodeDateToTimeSpec(object);
      return encodeTimeSpecToTimestamp(timeSpec);
    } else {
      return null;
    }
  }
  function decodeTimestampToTimeSpec(data) {
    const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
    switch (data.byteLength) {
      case 4: {
        const sec = view.getUint32(0);
        const nsec = 0;
        return { sec, nsec };
      }
      case 8: {
        const nsec30AndSecHigh2 = view.getUint32(0);
        const secLow32 = view.getUint32(4);
        const sec = (nsec30AndSecHigh2 & 3) * 4294967296 + secLow32;
        const nsec = nsec30AndSecHigh2 >>> 2;
        return { sec, nsec };
      }
      case 12: {
        const sec = getInt64(view, 4);
        const nsec = view.getUint32(0);
        return { sec, nsec };
      }
      default:
        throw new DecodeError(`Unrecognized data size for timestamp (expected 4, 8, or 12): ${data.length}`);
    }
  }
  function decodeTimestampExtension(data) {
    const timeSpec = decodeTimestampToTimeSpec(data);
    return new Date(timeSpec.sec * 1e3 + timeSpec.nsec / 1e6);
  }
  var EXT_TIMESTAMP, TIMESTAMP32_MAX_SEC, TIMESTAMP64_MAX_SEC, timestampExtension;
  var init_timestamp = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/timestamp.mjs"() {
      init_DecodeError();
      init_int();
      EXT_TIMESTAMP = -1;
      TIMESTAMP32_MAX_SEC = 4294967296 - 1;
      TIMESTAMP64_MAX_SEC = 17179869184 - 1;
      timestampExtension = {
        type: EXT_TIMESTAMP,
        encode: encodeTimestampExtension,
        decode: decodeTimestampExtension
      };
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/ExtensionCodec.mjs
  var _ExtensionCodec, ExtensionCodec;
  var init_ExtensionCodec = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/ExtensionCodec.mjs"() {
      init_ExtData();
      init_timestamp();
      _ExtensionCodec = class _ExtensionCodec {
        constructor() {
          // ensures ExtensionCodecType<X> matches ExtensionCodec<X>
          // this will make type errors a lot more clear
          // eslint-disable-next-line @typescript-eslint/naming-convention
          __publicField(this, "__brand");
          // built-in extensions
          __publicField(this, "builtInEncoders", []);
          __publicField(this, "builtInDecoders", []);
          // custom extensions
          __publicField(this, "encoders", []);
          __publicField(this, "decoders", []);
          this.register(timestampExtension);
        }
        register({ type, encode: encode3, decode: decode3 }) {
          if (type >= 0) {
            this.encoders[type] = encode3;
            this.decoders[type] = decode3;
          } else {
            const index2 = -1 - type;
            this.builtInEncoders[index2] = encode3;
            this.builtInDecoders[index2] = decode3;
          }
        }
        tryToEncode(object, context) {
          for (let i = 0; i < this.builtInEncoders.length; i++) {
            const encodeExt = this.builtInEncoders[i];
            if (encodeExt != null) {
              const data = encodeExt(object, context);
              if (data != null) {
                const type = -1 - i;
                return new ExtData(type, data);
              }
            }
          }
          for (let i = 0; i < this.encoders.length; i++) {
            const encodeExt = this.encoders[i];
            if (encodeExt != null) {
              const data = encodeExt(object, context);
              if (data != null) {
                const type = i;
                return new ExtData(type, data);
              }
            }
          }
          if (object instanceof ExtData) {
            return object;
          }
          return null;
        }
        decode(data, type, context) {
          const decodeExt = type < 0 ? this.builtInDecoders[-1 - type] : this.decoders[type];
          if (decodeExt) {
            return decodeExt(data, type, context);
          } else {
            return new ExtData(type, data);
          }
        }
      };
      __publicField(_ExtensionCodec, "defaultCodec", new _ExtensionCodec());
      ExtensionCodec = _ExtensionCodec;
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/utils/typedArrays.mjs
  function isArrayBufferLike(buffer) {
    return buffer instanceof ArrayBuffer || typeof SharedArrayBuffer !== "undefined" && buffer instanceof SharedArrayBuffer;
  }
  function ensureUint8Array(buffer) {
    if (buffer instanceof Uint8Array) {
      return buffer;
    } else if (ArrayBuffer.isView(buffer)) {
      return new Uint8Array(buffer.buffer, buffer.byteOffset, buffer.byteLength);
    } else if (isArrayBufferLike(buffer)) {
      return new Uint8Array(buffer);
    } else {
      return Uint8Array.from(buffer);
    }
  }
  var init_typedArrays = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/utils/typedArrays.mjs"() {
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/Encoder.mjs
  var DEFAULT_MAX_DEPTH, DEFAULT_INITIAL_BUFFER_SIZE, Encoder;
  var init_Encoder = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/Encoder.mjs"() {
      init_utf8();
      init_ExtensionCodec();
      init_int();
      init_typedArrays();
      DEFAULT_MAX_DEPTH = 100;
      DEFAULT_INITIAL_BUFFER_SIZE = 2048;
      Encoder = class _Encoder {
        constructor(options) {
          __publicField(this, "extensionCodec");
          __publicField(this, "context");
          __publicField(this, "useBigInt64");
          __publicField(this, "maxDepth");
          __publicField(this, "initialBufferSize");
          __publicField(this, "sortKeys");
          __publicField(this, "forceFloat32");
          __publicField(this, "ignoreUndefined");
          __publicField(this, "forceIntegerToFloat");
          __publicField(this, "pos");
          __publicField(this, "view");
          __publicField(this, "bytes");
          __publicField(this, "entered", false);
          this.extensionCodec = options?.extensionCodec ?? ExtensionCodec.defaultCodec;
          this.context = options?.context;
          this.useBigInt64 = options?.useBigInt64 ?? false;
          this.maxDepth = options?.maxDepth ?? DEFAULT_MAX_DEPTH;
          this.initialBufferSize = options?.initialBufferSize ?? DEFAULT_INITIAL_BUFFER_SIZE;
          this.sortKeys = options?.sortKeys ?? false;
          this.forceFloat32 = options?.forceFloat32 ?? false;
          this.ignoreUndefined = options?.ignoreUndefined ?? false;
          this.forceIntegerToFloat = options?.forceIntegerToFloat ?? false;
          this.pos = 0;
          this.view = new DataView(new ArrayBuffer(this.initialBufferSize));
          this.bytes = new Uint8Array(this.view.buffer);
        }
        clone() {
          return new _Encoder({
            extensionCodec: this.extensionCodec,
            context: this.context,
            useBigInt64: this.useBigInt64,
            maxDepth: this.maxDepth,
            initialBufferSize: this.initialBufferSize,
            sortKeys: this.sortKeys,
            forceFloat32: this.forceFloat32,
            ignoreUndefined: this.ignoreUndefined,
            forceIntegerToFloat: this.forceIntegerToFloat
          });
        }
        reinitializeState() {
          this.pos = 0;
        }
        /**
         * This is almost equivalent to {@link Encoder#encode}, but it returns an reference of the encoder's internal buffer and thus much faster than {@link Encoder#encode}.
         *
         * @returns Encodes the object and returns a shared reference the encoder's internal buffer.
         */
        encodeSharedRef(object) {
          if (this.entered) {
            const instance = this.clone();
            return instance.encodeSharedRef(object);
          }
          try {
            this.entered = true;
            this.reinitializeState();
            this.doEncode(object, 1);
            return this.bytes.subarray(0, this.pos);
          } finally {
            this.entered = false;
          }
        }
        /**
         * @returns Encodes the object and returns a copy of the encoder's internal buffer.
         */
        encode(object) {
          if (this.entered) {
            const instance = this.clone();
            return instance.encode(object);
          }
          try {
            this.entered = true;
            this.reinitializeState();
            this.doEncode(object, 1);
            return this.bytes.slice(0, this.pos);
          } finally {
            this.entered = false;
          }
        }
        doEncode(object, depth) {
          if (depth > this.maxDepth) {
            throw new Error(`Too deep objects in depth ${depth}`);
          }
          if (object == null) {
            this.encodeNil();
          } else if (typeof object === "boolean") {
            this.encodeBoolean(object);
          } else if (typeof object === "number") {
            if (!this.forceIntegerToFloat) {
              this.encodeNumber(object);
            } else {
              this.encodeNumberAsFloat(object);
            }
          } else if (typeof object === "string") {
            this.encodeString(object);
          } else if (this.useBigInt64 && typeof object === "bigint") {
            this.encodeBigInt64(object);
          } else {
            this.encodeObject(object, depth);
          }
        }
        ensureBufferSizeToWrite(sizeToWrite) {
          const requiredSize = this.pos + sizeToWrite;
          if (this.view.byteLength < requiredSize) {
            this.resizeBuffer(requiredSize * 2);
          }
        }
        resizeBuffer(newSize) {
          const newBuffer = new ArrayBuffer(newSize);
          const newBytes = new Uint8Array(newBuffer);
          const newView = new DataView(newBuffer);
          newBytes.set(this.bytes);
          this.view = newView;
          this.bytes = newBytes;
        }
        encodeNil() {
          this.writeU8(192);
        }
        encodeBoolean(object) {
          if (object === false) {
            this.writeU8(194);
          } else {
            this.writeU8(195);
          }
        }
        encodeNumber(object) {
          if (!this.forceIntegerToFloat && Number.isSafeInteger(object)) {
            if (object >= 0) {
              if (object < 128) {
                this.writeU8(object);
              } else if (object < 256) {
                this.writeU8(204);
                this.writeU8(object);
              } else if (object < 65536) {
                this.writeU8(205);
                this.writeU16(object);
              } else if (object < 4294967296) {
                this.writeU8(206);
                this.writeU32(object);
              } else if (!this.useBigInt64) {
                this.writeU8(207);
                this.writeU64(object);
              } else {
                this.encodeNumberAsFloat(object);
              }
            } else {
              if (object >= -32) {
                this.writeU8(224 | object + 32);
              } else if (object >= -128) {
                this.writeU8(208);
                this.writeI8(object);
              } else if (object >= -32768) {
                this.writeU8(209);
                this.writeI16(object);
              } else if (object >= -2147483648) {
                this.writeU8(210);
                this.writeI32(object);
              } else if (!this.useBigInt64) {
                this.writeU8(211);
                this.writeI64(object);
              } else {
                this.encodeNumberAsFloat(object);
              }
            }
          } else {
            this.encodeNumberAsFloat(object);
          }
        }
        encodeNumberAsFloat(object) {
          if (this.forceFloat32) {
            this.writeU8(202);
            this.writeF32(object);
          } else {
            this.writeU8(203);
            this.writeF64(object);
          }
        }
        encodeBigInt64(object) {
          if (object >= BigInt(0)) {
            this.writeU8(207);
            this.writeBigUint64(object);
          } else {
            this.writeU8(211);
            this.writeBigInt64(object);
          }
        }
        writeStringHeader(byteLength) {
          if (byteLength < 32) {
            this.writeU8(160 + byteLength);
          } else if (byteLength < 256) {
            this.writeU8(217);
            this.writeU8(byteLength);
          } else if (byteLength < 65536) {
            this.writeU8(218);
            this.writeU16(byteLength);
          } else if (byteLength < 4294967296) {
            this.writeU8(219);
            this.writeU32(byteLength);
          } else {
            throw new Error(`Too long string: ${byteLength} bytes in UTF-8`);
          }
        }
        encodeString(object) {
          const maxHeaderSize = 1 + 4;
          const byteLength = utf8Count(object);
          this.ensureBufferSizeToWrite(maxHeaderSize + byteLength);
          this.writeStringHeader(byteLength);
          utf8Encode(object, this.bytes, this.pos);
          this.pos += byteLength;
        }
        encodeObject(object, depth) {
          const ext = this.extensionCodec.tryToEncode(object, this.context);
          if (ext != null) {
            this.encodeExtension(ext);
          } else if (Array.isArray(object)) {
            this.encodeArray(object, depth);
          } else if (ArrayBuffer.isView(object)) {
            this.encodeBinary(object);
          } else if (typeof object === "object") {
            this.encodeMap(object, depth);
          } else {
            throw new Error(`Unrecognized object: ${Object.prototype.toString.apply(object)}`);
          }
        }
        encodeBinary(object) {
          const size = object.byteLength;
          if (size < 256) {
            this.writeU8(196);
            this.writeU8(size);
          } else if (size < 65536) {
            this.writeU8(197);
            this.writeU16(size);
          } else if (size < 4294967296) {
            this.writeU8(198);
            this.writeU32(size);
          } else {
            throw new Error(`Too large binary: ${size}`);
          }
          const bytes = ensureUint8Array(object);
          this.writeU8a(bytes);
        }
        encodeArray(object, depth) {
          const size = object.length;
          if (size < 16) {
            this.writeU8(144 + size);
          } else if (size < 65536) {
            this.writeU8(220);
            this.writeU16(size);
          } else if (size < 4294967296) {
            this.writeU8(221);
            this.writeU32(size);
          } else {
            throw new Error(`Too large array: ${size}`);
          }
          for (const item of object) {
            this.doEncode(item, depth + 1);
          }
        }
        countWithoutUndefined(object, keys2) {
          let count = 0;
          for (const key2 of keys2) {
            if (object[key2] !== void 0) {
              count++;
            }
          }
          return count;
        }
        encodeMap(object, depth) {
          const keys2 = Object.keys(object);
          if (this.sortKeys) {
            keys2.sort();
          }
          const size = this.ignoreUndefined ? this.countWithoutUndefined(object, keys2) : keys2.length;
          if (size < 16) {
            this.writeU8(128 + size);
          } else if (size < 65536) {
            this.writeU8(222);
            this.writeU16(size);
          } else if (size < 4294967296) {
            this.writeU8(223);
            this.writeU32(size);
          } else {
            throw new Error(`Too large map object: ${size}`);
          }
          for (const key2 of keys2) {
            const value = object[key2];
            if (!(this.ignoreUndefined && value === void 0)) {
              this.encodeString(key2);
              this.doEncode(value, depth + 1);
            }
          }
        }
        encodeExtension(ext) {
          if (typeof ext.data === "function") {
            const data = ext.data(this.pos + 6);
            const size2 = data.length;
            if (size2 >= 4294967296) {
              throw new Error(`Too large extension object: ${size2}`);
            }
            this.writeU8(201);
            this.writeU32(size2);
            this.writeI8(ext.type);
            this.writeU8a(data);
            return;
          }
          const size = ext.data.length;
          if (size === 1) {
            this.writeU8(212);
          } else if (size === 2) {
            this.writeU8(213);
          } else if (size === 4) {
            this.writeU8(214);
          } else if (size === 8) {
            this.writeU8(215);
          } else if (size === 16) {
            this.writeU8(216);
          } else if (size < 256) {
            this.writeU8(199);
            this.writeU8(size);
          } else if (size < 65536) {
            this.writeU8(200);
            this.writeU16(size);
          } else if (size < 4294967296) {
            this.writeU8(201);
            this.writeU32(size);
          } else {
            throw new Error(`Too large extension object: ${size}`);
          }
          this.writeI8(ext.type);
          this.writeU8a(ext.data);
        }
        writeU8(value) {
          this.ensureBufferSizeToWrite(1);
          this.view.setUint8(this.pos, value);
          this.pos++;
        }
        writeU8a(values) {
          const size = values.length;
          this.ensureBufferSizeToWrite(size);
          this.bytes.set(values, this.pos);
          this.pos += size;
        }
        writeI8(value) {
          this.ensureBufferSizeToWrite(1);
          this.view.setInt8(this.pos, value);
          this.pos++;
        }
        writeU16(value) {
          this.ensureBufferSizeToWrite(2);
          this.view.setUint16(this.pos, value);
          this.pos += 2;
        }
        writeI16(value) {
          this.ensureBufferSizeToWrite(2);
          this.view.setInt16(this.pos, value);
          this.pos += 2;
        }
        writeU32(value) {
          this.ensureBufferSizeToWrite(4);
          this.view.setUint32(this.pos, value);
          this.pos += 4;
        }
        writeI32(value) {
          this.ensureBufferSizeToWrite(4);
          this.view.setInt32(this.pos, value);
          this.pos += 4;
        }
        writeF32(value) {
          this.ensureBufferSizeToWrite(4);
          this.view.setFloat32(this.pos, value);
          this.pos += 4;
        }
        writeF64(value) {
          this.ensureBufferSizeToWrite(8);
          this.view.setFloat64(this.pos, value);
          this.pos += 8;
        }
        writeU64(value) {
          this.ensureBufferSizeToWrite(8);
          setUint64(this.view, this.pos, value);
          this.pos += 8;
        }
        writeI64(value) {
          this.ensureBufferSizeToWrite(8);
          setInt64(this.view, this.pos, value);
          this.pos += 8;
        }
        writeBigUint64(value) {
          this.ensureBufferSizeToWrite(8);
          this.view.setBigUint64(this.pos, value);
          this.pos += 8;
        }
        writeBigInt64(value) {
          this.ensureBufferSizeToWrite(8);
          this.view.setBigInt64(this.pos, value);
          this.pos += 8;
        }
      };
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/encode.mjs
  function encode(value, options) {
    const encoder = new Encoder(options);
    return encoder.encodeSharedRef(value);
  }
  var init_encode = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/encode.mjs"() {
      init_Encoder();
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/utils/prettyByte.mjs
  function prettyByte(byte) {
    return `${byte < 0 ? "-" : ""}0x${Math.abs(byte).toString(16).padStart(2, "0")}`;
  }
  var init_prettyByte = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/utils/prettyByte.mjs"() {
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/CachedKeyDecoder.mjs
  var DEFAULT_MAX_KEY_LENGTH, DEFAULT_MAX_LENGTH_PER_KEY, CachedKeyDecoder;
  var init_CachedKeyDecoder = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/CachedKeyDecoder.mjs"() {
      init_utf8();
      DEFAULT_MAX_KEY_LENGTH = 16;
      DEFAULT_MAX_LENGTH_PER_KEY = 16;
      CachedKeyDecoder = class {
        constructor(maxKeyLength = DEFAULT_MAX_KEY_LENGTH, maxLengthPerKey = DEFAULT_MAX_LENGTH_PER_KEY) {
          __publicField(this, "hit", 0);
          __publicField(this, "miss", 0);
          __publicField(this, "caches");
          __publicField(this, "maxKeyLength");
          __publicField(this, "maxLengthPerKey");
          this.maxKeyLength = maxKeyLength;
          this.maxLengthPerKey = maxLengthPerKey;
          this.caches = [];
          for (let i = 0; i < this.maxKeyLength; i++) {
            this.caches.push([]);
          }
        }
        canBeCached(byteLength) {
          return byteLength > 0 && byteLength <= this.maxKeyLength;
        }
        find(bytes, inputOffset, byteLength) {
          const records = this.caches[byteLength - 1];
          FIND_CHUNK: for (const record of records) {
            const recordBytes = record.bytes;
            for (let j = 0; j < byteLength; j++) {
              if (recordBytes[j] !== bytes[inputOffset + j]) {
                continue FIND_CHUNK;
              }
            }
            return record.str;
          }
          return null;
        }
        store(bytes, value) {
          const records = this.caches[bytes.length - 1];
          const record = { bytes, str: value };
          if (records.length >= this.maxLengthPerKey) {
            records[Math.random() * records.length | 0] = record;
          } else {
            records.push(record);
          }
        }
        decode(bytes, inputOffset, byteLength) {
          const cachedValue = this.find(bytes, inputOffset, byteLength);
          if (cachedValue != null) {
            this.hit++;
            return cachedValue;
          }
          this.miss++;
          const str = utf8DecodeJs(bytes, inputOffset, byteLength);
          const slicedCopyOfBytes = Uint8Array.prototype.slice.call(bytes, inputOffset, inputOffset + byteLength);
          this.store(slicedCopyOfBytes, str);
          return str;
        }
      };
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/Decoder.mjs
  var STATE_ARRAY, STATE_MAP_KEY, STATE_MAP_VALUE, mapKeyConverter, StackPool, HEAD_BYTE_REQUIRED, EMPTY_VIEW, EMPTY_BYTES, MORE_DATA, sharedCachedKeyDecoder, Decoder;
  var init_Decoder = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/Decoder.mjs"() {
      init_prettyByte();
      init_ExtensionCodec();
      init_int();
      init_utf8();
      init_typedArrays();
      init_CachedKeyDecoder();
      init_DecodeError();
      STATE_ARRAY = "array";
      STATE_MAP_KEY = "map_key";
      STATE_MAP_VALUE = "map_value";
      mapKeyConverter = (key2) => {
        if (typeof key2 === "string" || typeof key2 === "number") {
          return key2;
        }
        throw new DecodeError("The type of key must be string or number but " + typeof key2);
      };
      StackPool = class {
        constructor() {
          __publicField(this, "stack", []);
          __publicField(this, "stackHeadPosition", -1);
        }
        get length() {
          return this.stackHeadPosition + 1;
        }
        top() {
          return this.stack[this.stackHeadPosition];
        }
        pushArrayState(size) {
          const state = this.getUninitializedStateFromPool();
          state.type = STATE_ARRAY;
          state.position = 0;
          state.size = size;
          state.array = new Array(size);
        }
        pushMapState(size) {
          const state = this.getUninitializedStateFromPool();
          state.type = STATE_MAP_KEY;
          state.readCount = 0;
          state.size = size;
          state.map = {};
        }
        getUninitializedStateFromPool() {
          this.stackHeadPosition++;
          if (this.stackHeadPosition === this.stack.length) {
            const partialState = {
              type: void 0,
              size: 0,
              array: void 0,
              position: 0,
              readCount: 0,
              map: void 0,
              key: null
            };
            this.stack.push(partialState);
          }
          return this.stack[this.stackHeadPosition];
        }
        release(state) {
          const topStackState = this.stack[this.stackHeadPosition];
          if (topStackState !== state) {
            throw new Error("Invalid stack state. Released state is not on top of the stack.");
          }
          if (state.type === STATE_ARRAY) {
            const partialState = state;
            partialState.size = 0;
            partialState.array = void 0;
            partialState.position = 0;
            partialState.type = void 0;
          }
          if (state.type === STATE_MAP_KEY || state.type === STATE_MAP_VALUE) {
            const partialState = state;
            partialState.size = 0;
            partialState.map = void 0;
            partialState.readCount = 0;
            partialState.type = void 0;
          }
          this.stackHeadPosition--;
        }
        reset() {
          this.stack.length = 0;
          this.stackHeadPosition = -1;
        }
      };
      HEAD_BYTE_REQUIRED = -1;
      EMPTY_VIEW = new DataView(new ArrayBuffer(0));
      EMPTY_BYTES = new Uint8Array(EMPTY_VIEW.buffer);
      try {
        EMPTY_VIEW.getInt8(0);
      } catch (e) {
        if (!(e instanceof RangeError)) {
          throw new Error("This module is not supported in the current JavaScript engine because DataView does not throw RangeError on out-of-bounds access");
        }
      }
      MORE_DATA = new RangeError("Insufficient data");
      sharedCachedKeyDecoder = new CachedKeyDecoder();
      Decoder = class _Decoder {
        constructor(options) {
          __publicField(this, "extensionCodec");
          __publicField(this, "context");
          __publicField(this, "useBigInt64");
          __publicField(this, "rawStrings");
          __publicField(this, "maxStrLength");
          __publicField(this, "maxBinLength");
          __publicField(this, "maxArrayLength");
          __publicField(this, "maxMapLength");
          __publicField(this, "maxExtLength");
          __publicField(this, "keyDecoder");
          __publicField(this, "mapKeyConverter");
          __publicField(this, "totalPos", 0);
          __publicField(this, "pos", 0);
          __publicField(this, "view", EMPTY_VIEW);
          __publicField(this, "bytes", EMPTY_BYTES);
          __publicField(this, "headByte", HEAD_BYTE_REQUIRED);
          __publicField(this, "stack", new StackPool());
          __publicField(this, "entered", false);
          this.extensionCodec = options?.extensionCodec ?? ExtensionCodec.defaultCodec;
          this.context = options?.context;
          this.useBigInt64 = options?.useBigInt64 ?? false;
          this.rawStrings = options?.rawStrings ?? false;
          this.maxStrLength = options?.maxStrLength ?? UINT32_MAX;
          this.maxBinLength = options?.maxBinLength ?? UINT32_MAX;
          this.maxArrayLength = options?.maxArrayLength ?? UINT32_MAX;
          this.maxMapLength = options?.maxMapLength ?? UINT32_MAX;
          this.maxExtLength = options?.maxExtLength ?? UINT32_MAX;
          this.keyDecoder = options?.keyDecoder !== void 0 ? options.keyDecoder : sharedCachedKeyDecoder;
          this.mapKeyConverter = options?.mapKeyConverter ?? mapKeyConverter;
        }
        clone() {
          return new _Decoder({
            extensionCodec: this.extensionCodec,
            context: this.context,
            useBigInt64: this.useBigInt64,
            rawStrings: this.rawStrings,
            maxStrLength: this.maxStrLength,
            maxBinLength: this.maxBinLength,
            maxArrayLength: this.maxArrayLength,
            maxMapLength: this.maxMapLength,
            maxExtLength: this.maxExtLength,
            keyDecoder: this.keyDecoder
          });
        }
        reinitializeState() {
          this.totalPos = 0;
          this.headByte = HEAD_BYTE_REQUIRED;
          this.stack.reset();
        }
        setBuffer(buffer) {
          const bytes = ensureUint8Array(buffer);
          this.bytes = bytes;
          this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
          this.pos = 0;
        }
        appendBuffer(buffer) {
          if (this.headByte === HEAD_BYTE_REQUIRED && !this.hasRemaining(1)) {
            this.setBuffer(buffer);
          } else {
            const remainingData = this.bytes.subarray(this.pos);
            const newData = ensureUint8Array(buffer);
            const newBuffer = new Uint8Array(remainingData.length + newData.length);
            newBuffer.set(remainingData);
            newBuffer.set(newData, remainingData.length);
            this.setBuffer(newBuffer);
          }
        }
        hasRemaining(size) {
          return this.view.byteLength - this.pos >= size;
        }
        createExtraByteError(posToShow) {
          const { view, pos } = this;
          return new RangeError(`Extra ${view.byteLength - pos} of ${view.byteLength} byte(s) found at buffer[${posToShow}]`);
        }
        /**
         * @throws {@link DecodeError}
         * @throws {@link RangeError}
         */
        decode(buffer) {
          if (this.entered) {
            const instance = this.clone();
            return instance.decode(buffer);
          }
          try {
            this.entered = true;
            this.reinitializeState();
            this.setBuffer(buffer);
            const object = this.doDecodeSync();
            if (this.hasRemaining(1)) {
              throw this.createExtraByteError(this.pos);
            }
            return object;
          } finally {
            this.entered = false;
          }
        }
        *decodeMulti(buffer) {
          if (this.entered) {
            const instance = this.clone();
            yield* instance.decodeMulti(buffer);
            return;
          }
          try {
            this.entered = true;
            this.reinitializeState();
            this.setBuffer(buffer);
            while (this.hasRemaining(1)) {
              yield this.doDecodeSync();
            }
          } finally {
            this.entered = false;
          }
        }
        async decodeAsync(stream) {
          if (this.entered) {
            const instance = this.clone();
            return instance.decodeAsync(stream);
          }
          try {
            this.entered = true;
            let decoded = false;
            let object;
            for await (const buffer of stream) {
              if (decoded) {
                this.entered = false;
                throw this.createExtraByteError(this.totalPos);
              }
              this.appendBuffer(buffer);
              try {
                object = this.doDecodeSync();
                decoded = true;
              } catch (e) {
                if (!(e instanceof RangeError)) {
                  throw e;
                }
              }
              this.totalPos += this.pos;
            }
            if (decoded) {
              if (this.hasRemaining(1)) {
                throw this.createExtraByteError(this.totalPos);
              }
              return object;
            }
            const { headByte, pos, totalPos } = this;
            throw new RangeError(`Insufficient data in parsing ${prettyByte(headByte)} at ${totalPos} (${pos} in the current buffer)`);
          } finally {
            this.entered = false;
          }
        }
        decodeArrayStream(stream) {
          return this.decodeMultiAsync(stream, true);
        }
        decodeStream(stream) {
          return this.decodeMultiAsync(stream, false);
        }
        async *decodeMultiAsync(stream, isArray) {
          if (this.entered) {
            const instance = this.clone();
            yield* instance.decodeMultiAsync(stream, isArray);
            return;
          }
          try {
            this.entered = true;
            let isArrayHeaderRequired = isArray;
            let arrayItemsLeft = -1;
            for await (const buffer of stream) {
              if (isArray && arrayItemsLeft === 0) {
                throw this.createExtraByteError(this.totalPos);
              }
              this.appendBuffer(buffer);
              if (isArrayHeaderRequired) {
                arrayItemsLeft = this.readArraySize();
                isArrayHeaderRequired = false;
                this.complete();
              }
              try {
                while (true) {
                  yield this.doDecodeSync();
                  if (--arrayItemsLeft === 0) {
                    break;
                  }
                }
              } catch (e) {
                if (!(e instanceof RangeError)) {
                  throw e;
                }
              }
              this.totalPos += this.pos;
            }
          } finally {
            this.entered = false;
          }
        }
        doDecodeSync() {
          DECODE: while (true) {
            const headByte = this.readHeadByte();
            let object;
            if (headByte >= 224) {
              object = headByte - 256;
            } else if (headByte < 192) {
              if (headByte < 128) {
                object = headByte;
              } else if (headByte < 144) {
                const size = headByte - 128;
                if (size !== 0) {
                  this.pushMapState(size);
                  this.complete();
                  continue DECODE;
                } else {
                  object = {};
                }
              } else if (headByte < 160) {
                const size = headByte - 144;
                if (size !== 0) {
                  this.pushArrayState(size);
                  this.complete();
                  continue DECODE;
                } else {
                  object = [];
                }
              } else {
                const byteLength = headByte - 160;
                object = this.decodeString(byteLength, 0);
              }
            } else if (headByte === 192) {
              object = null;
            } else if (headByte === 194) {
              object = false;
            } else if (headByte === 195) {
              object = true;
            } else if (headByte === 202) {
              object = this.readF32();
            } else if (headByte === 203) {
              object = this.readF64();
            } else if (headByte === 204) {
              object = this.readU8();
            } else if (headByte === 205) {
              object = this.readU16();
            } else if (headByte === 206) {
              object = this.readU32();
            } else if (headByte === 207) {
              if (this.useBigInt64) {
                object = this.readU64AsBigInt();
              } else {
                object = this.readU64();
              }
            } else if (headByte === 208) {
              object = this.readI8();
            } else if (headByte === 209) {
              object = this.readI16();
            } else if (headByte === 210) {
              object = this.readI32();
            } else if (headByte === 211) {
              if (this.useBigInt64) {
                object = this.readI64AsBigInt();
              } else {
                object = this.readI64();
              }
            } else if (headByte === 217) {
              const byteLength = this.lookU8();
              object = this.decodeString(byteLength, 1);
            } else if (headByte === 218) {
              const byteLength = this.lookU16();
              object = this.decodeString(byteLength, 2);
            } else if (headByte === 219) {
              const byteLength = this.lookU32();
              object = this.decodeString(byteLength, 4);
            } else if (headByte === 220) {
              const size = this.readU16();
              if (size !== 0) {
                this.pushArrayState(size);
                this.complete();
                continue DECODE;
              } else {
                object = [];
              }
            } else if (headByte === 221) {
              const size = this.readU32();
              if (size !== 0) {
                this.pushArrayState(size);
                this.complete();
                continue DECODE;
              } else {
                object = [];
              }
            } else if (headByte === 222) {
              const size = this.readU16();
              if (size !== 0) {
                this.pushMapState(size);
                this.complete();
                continue DECODE;
              } else {
                object = {};
              }
            } else if (headByte === 223) {
              const size = this.readU32();
              if (size !== 0) {
                this.pushMapState(size);
                this.complete();
                continue DECODE;
              } else {
                object = {};
              }
            } else if (headByte === 196) {
              const size = this.lookU8();
              object = this.decodeBinary(size, 1);
            } else if (headByte === 197) {
              const size = this.lookU16();
              object = this.decodeBinary(size, 2);
            } else if (headByte === 198) {
              const size = this.lookU32();
              object = this.decodeBinary(size, 4);
            } else if (headByte === 212) {
              object = this.decodeExtension(1, 0);
            } else if (headByte === 213) {
              object = this.decodeExtension(2, 0);
            } else if (headByte === 214) {
              object = this.decodeExtension(4, 0);
            } else if (headByte === 215) {
              object = this.decodeExtension(8, 0);
            } else if (headByte === 216) {
              object = this.decodeExtension(16, 0);
            } else if (headByte === 199) {
              const size = this.lookU8();
              object = this.decodeExtension(size, 1);
            } else if (headByte === 200) {
              const size = this.lookU16();
              object = this.decodeExtension(size, 2);
            } else if (headByte === 201) {
              const size = this.lookU32();
              object = this.decodeExtension(size, 4);
            } else {
              throw new DecodeError(`Unrecognized type byte: ${prettyByte(headByte)}`);
            }
            this.complete();
            const stack = this.stack;
            while (stack.length > 0) {
              const state = stack.top();
              if (state.type === STATE_ARRAY) {
                state.array[state.position] = object;
                state.position++;
                if (state.position === state.size) {
                  object = state.array;
                  stack.release(state);
                } else {
                  continue DECODE;
                }
              } else if (state.type === STATE_MAP_KEY) {
                if (object === "__proto__") {
                  throw new DecodeError("The key __proto__ is not allowed");
                }
                state.key = this.mapKeyConverter(object);
                state.type = STATE_MAP_VALUE;
                continue DECODE;
              } else {
                state.map[state.key] = object;
                state.readCount++;
                if (state.readCount === state.size) {
                  object = state.map;
                  stack.release(state);
                } else {
                  state.key = null;
                  state.type = STATE_MAP_KEY;
                  continue DECODE;
                }
              }
            }
            return object;
          }
        }
        readHeadByte() {
          if (this.headByte === HEAD_BYTE_REQUIRED) {
            this.headByte = this.readU8();
          }
          return this.headByte;
        }
        complete() {
          this.headByte = HEAD_BYTE_REQUIRED;
        }
        readArraySize() {
          const headByte = this.readHeadByte();
          switch (headByte) {
            case 220:
              return this.readU16();
            case 221:
              return this.readU32();
            default: {
              if (headByte < 160) {
                return headByte - 144;
              } else {
                throw new DecodeError(`Unrecognized array type byte: ${prettyByte(headByte)}`);
              }
            }
          }
        }
        pushMapState(size) {
          if (size > this.maxMapLength) {
            throw new DecodeError(`Max length exceeded: map length (${size}) > maxMapLengthLength (${this.maxMapLength})`);
          }
          this.stack.pushMapState(size);
        }
        pushArrayState(size) {
          if (size > this.maxArrayLength) {
            throw new DecodeError(`Max length exceeded: array length (${size}) > maxArrayLength (${this.maxArrayLength})`);
          }
          this.stack.pushArrayState(size);
        }
        decodeString(byteLength, headerOffset) {
          if (!this.rawStrings || this.stateIsMapKey()) {
            return this.decodeUtf8String(byteLength, headerOffset);
          }
          return this.decodeBinary(byteLength, headerOffset);
        }
        /**
         * @throws {@link RangeError}
         */
        decodeUtf8String(byteLength, headerOffset) {
          if (byteLength > this.maxStrLength) {
            throw new DecodeError(`Max length exceeded: UTF-8 byte length (${byteLength}) > maxStrLength (${this.maxStrLength})`);
          }
          if (this.bytes.byteLength < this.pos + headerOffset + byteLength) {
            throw MORE_DATA;
          }
          const offset = this.pos + headerOffset;
          let object;
          if (this.stateIsMapKey() && this.keyDecoder?.canBeCached(byteLength)) {
            object = this.keyDecoder.decode(this.bytes, offset, byteLength);
          } else {
            object = utf8Decode(this.bytes, offset, byteLength);
          }
          this.pos += headerOffset + byteLength;
          return object;
        }
        stateIsMapKey() {
          if (this.stack.length > 0) {
            const state = this.stack.top();
            return state.type === STATE_MAP_KEY;
          }
          return false;
        }
        /**
         * @throws {@link RangeError}
         */
        decodeBinary(byteLength, headOffset) {
          if (byteLength > this.maxBinLength) {
            throw new DecodeError(`Max length exceeded: bin length (${byteLength}) > maxBinLength (${this.maxBinLength})`);
          }
          if (!this.hasRemaining(byteLength + headOffset)) {
            throw MORE_DATA;
          }
          const offset = this.pos + headOffset;
          const object = this.bytes.subarray(offset, offset + byteLength);
          this.pos += headOffset + byteLength;
          return object;
        }
        decodeExtension(size, headOffset) {
          if (size > this.maxExtLength) {
            throw new DecodeError(`Max length exceeded: ext length (${size}) > maxExtLength (${this.maxExtLength})`);
          }
          const extType = this.view.getInt8(this.pos + headOffset);
          const data = this.decodeBinary(
            size,
            headOffset + 1
            /* extType */
          );
          return this.extensionCodec.decode(data, extType, this.context);
        }
        lookU8() {
          return this.view.getUint8(this.pos);
        }
        lookU16() {
          return this.view.getUint16(this.pos);
        }
        lookU32() {
          return this.view.getUint32(this.pos);
        }
        readU8() {
          const value = this.view.getUint8(this.pos);
          this.pos++;
          return value;
        }
        readI8() {
          const value = this.view.getInt8(this.pos);
          this.pos++;
          return value;
        }
        readU16() {
          const value = this.view.getUint16(this.pos);
          this.pos += 2;
          return value;
        }
        readI16() {
          const value = this.view.getInt16(this.pos);
          this.pos += 2;
          return value;
        }
        readU32() {
          const value = this.view.getUint32(this.pos);
          this.pos += 4;
          return value;
        }
        readI32() {
          const value = this.view.getInt32(this.pos);
          this.pos += 4;
          return value;
        }
        readU64() {
          const value = getUint64(this.view, this.pos);
          this.pos += 8;
          return value;
        }
        readI64() {
          const value = getInt64(this.view, this.pos);
          this.pos += 8;
          return value;
        }
        readU64AsBigInt() {
          const value = this.view.getBigUint64(this.pos);
          this.pos += 8;
          return value;
        }
        readI64AsBigInt() {
          const value = this.view.getBigInt64(this.pos);
          this.pos += 8;
          return value;
        }
        readF32() {
          const value = this.view.getFloat32(this.pos);
          this.pos += 4;
          return value;
        }
        readF64() {
          const value = this.view.getFloat64(this.pos);
          this.pos += 8;
          return value;
        }
      };
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/decode.mjs
  function decode(buffer, options) {
    const decoder = new Decoder(options);
    return decoder.decode(buffer);
  }
  function decodeMulti(buffer, options) {
    const decoder = new Decoder(options);
    return decoder.decodeMulti(buffer);
  }
  var init_decode = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/decode.mjs"() {
      init_Decoder();
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/utils/stream.mjs
  function isAsyncIterable(object) {
    return object[Symbol.asyncIterator] != null;
  }
  async function* asyncIterableFromStream(stream) {
    const reader = stream.getReader();
    try {
      while (true) {
        const { done, value } = await reader.read();
        if (done) {
          return;
        }
        yield value;
      }
    } finally {
      reader.releaseLock();
    }
  }
  function ensureAsyncIterable(streamLike) {
    if (isAsyncIterable(streamLike)) {
      return streamLike;
    } else {
      return asyncIterableFromStream(streamLike);
    }
  }
  var init_stream = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/utils/stream.mjs"() {
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/decodeAsync.mjs
  async function decodeAsync(streamLike, options) {
    const stream = ensureAsyncIterable(streamLike);
    const decoder = new Decoder(options);
    return decoder.decodeAsync(stream);
  }
  function decodeArrayStream(streamLike, options) {
    const stream = ensureAsyncIterable(streamLike);
    const decoder = new Decoder(options);
    return decoder.decodeArrayStream(stream);
  }
  function decodeMultiStream(streamLike, options) {
    const stream = ensureAsyncIterable(streamLike);
    const decoder = new Decoder(options);
    return decoder.decodeStream(stream);
  }
  var init_decodeAsync = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/decodeAsync.mjs"() {
      init_Decoder();
      init_stream();
    }
  });

  // node_modules/@msgpack/msgpack/dist.esm/index.mjs
  var dist_exports = {};
  __export(dist_exports, {
    DecodeError: () => DecodeError,
    Decoder: () => Decoder,
    EXT_TIMESTAMP: () => EXT_TIMESTAMP,
    Encoder: () => Encoder,
    ExtData: () => ExtData,
    ExtensionCodec: () => ExtensionCodec,
    decode: () => decode,
    decodeArrayStream: () => decodeArrayStream,
    decodeAsync: () => decodeAsync,
    decodeMulti: () => decodeMulti,
    decodeMultiStream: () => decodeMultiStream,
    decodeTimestampExtension: () => decodeTimestampExtension,
    decodeTimestampToTimeSpec: () => decodeTimestampToTimeSpec,
    encode: () => encode,
    encodeDateToTimeSpec: () => encodeDateToTimeSpec,
    encodeTimeSpecToTimestamp: () => encodeTimeSpecToTimestamp,
    encodeTimestampExtension: () => encodeTimestampExtension
  });
  var init_dist = __esm({
    "node_modules/@msgpack/msgpack/dist.esm/index.mjs"() {
      init_encode();
      init_decode();
      init_decodeAsync();
      init_Decoder();
      init_DecodeError();
      init_Encoder();
      init_ExtensionCodec();
      init_ExtData();
      init_timestamp();
    }
  });

  // src/pixel3d/index.ts
  var index_exports = {};
  __export(index_exports, {
    boot: () => boot,
    bootSession: () => bootSession,
    configure: () => configure,
    createTvNavigation: () => createTvNavigation,
    mount: () => mount
  });

  // src/input/controller.ts
  var InputController = class {
    constructor(profile) {
      this.profile = profile;
      this.sources = /* @__PURE__ */ new Map();
    }
    event(event) {
      const source = event.source || `${event.device}:${event.code}`;
      const previous = this.sources.get(source);
      if (event.cancel) {
        this.sources.delete(source);
        return;
      }
      let binding;
      if (event.device === "virtual") binding = event.input ? { input: event.input, mode: event.mode } : void 0;
      else if (event.device === "keyboard") binding = this.profile.keys[event.code];
      else binding = this.profile[event.device][event.code];
      const command = (event.device === "keyboard" ? this.profile.commands[event.code] : void 0) || (binding && typeof binding !== "string" ? binding.command : void 0);
      if (command) {
        const def2 = binding && typeof binding !== "string" ? binding : void 0;
        const pressed = typeof event.value === "boolean" ? event.value : Number(event.value) * (def2?.invert ? -1 : 1) > (def2?.threshold ?? 0.5);
        this.sources.set(source, { input: "", mode: "button", value: pressed, pending: false });
        if (pressed && !previous?.value) return command;
        return;
      }
      if (!binding) {
        this.sources.delete(source);
        return;
      }
      const def = typeof binding === "string" ? { input: binding } : binding;
      if (!def.input) return;
      const isMouseDelta = event.device === "mouse" && /^(Move|Wheel)[XY]$/.test(event.code);
      const digitalAxis = event.device === "gamepad" && /[+-]$/.test(event.code);
      const mode = def.mode || (isMouseDelta ? "delta" : typeof event.value === "boolean" || /^Button/.test(event.code) || digitalAxis ? "button" : "value");
      let value = Number(event.value);
      if (def.invert) value = -value;
      if (event.device === "gamepad" && !/^Button/.test(event.code)) {
        const deadzone = def.deadzone ?? 0.18;
        value = Math.abs(value) <= deadzone ? 0 : Math.sign(value) * (Math.abs(value) - deadzone) / (1 - deadzone);
      }
      value *= def.scale ?? 1;
      if (mode === "button") {
        const down = value > (def.threshold ?? 0.5);
        this.sources.set(source, { input: def.input, mode, value: down, pending: Boolean(previous?.pending || down && !previous?.value) });
      } else {
        this.sources.set(source, { input: def.input, mode, value: mode === "delta" ? Number(previous?.value || 0) + value : value, pending: false });
      }
    }
    /** Queued presses survive a down/up between ticks; deltas drain exactly once. */
    sample(dt) {
      const buttons = /* @__PURE__ */ Object.create(null);
      const axes = /* @__PURE__ */ Object.create(null);
      const deltas = /* @__PURE__ */ Object.create(null);
      for (const entry of this.sources.values()) {
        if (!entry.input) continue;
        if (entry.mode === "button") buttons[entry.input] = Boolean(buttons[entry.input] || entry.value || entry.pending);
        else if (entry.mode === "value") {
          if (Math.abs(Number(entry.value)) >= Math.abs(axes[entry.input] || 0)) axes[entry.input] = Number(entry.value);
        } else {
          const scale = entry.mode === "rate" ? Math.max(0, Math.min(0.25, dt)) : 1;
          deltas[entry.input] = (deltas[entry.input] || 0) + Number(entry.value) * scale;
        }
        entry.pending = false;
        if (entry.mode === "delta") entry.value = 0;
      }
      const result = { ...buttons, ...axes };
      for (const [input, value] of Object.entries(deltas)) result[input] = Number(result[input] || 0) + value;
      return result;
    }
    /** Browser Gamepad API or a native adapter can supply the same normalized pads. */
    gamepads(pads) {
      const live = /* @__PURE__ */ new Set();
      const commands = [];
      for (const pad of pads) {
        if (!pad) continue;
        for (const code of Object.keys(this.profile.gamepad)) {
          const match = code.match(/^(Button|Axis)(\d+)([+-])?$/);
          if (!match) continue;
          const source = `pad:${pad.index}:${code}`;
          live.add(source);
          let value = match[1] === "Button" ? pad.buttons[Number(match[2])]?.value || 0 : pad.axes[Number(match[2])] || 0;
          if (match[3]) value = Math.max(0, value * (match[3] === "-" ? -1 : 1));
          const command = this.event({ device: "gamepad", code, value, source });
          if (command) commands.push(command);
        }
      }
      for (const source of this.sources.keys()) if (source.startsWith("pad:") && !live.has(source)) this.sources.delete(source);
      return commands;
    }
    clear(keepCommands = false) {
      if (!keepCommands) this.sources.clear();
      else for (const [key2, source] of this.sources) if (source.input) this.sources.delete(key2);
    }
  };

  // src/input/game.ts
  var isPausableStatus = (status) => ["playing", "intro", "landing", "departing", "ending", "credits"].includes(String(status));
  var GameControls = class {
    constructor(profile, game) {
      this.game = game;
      this.controller = new InputController(profile);
    }
    get profile() {
      return this.controller.profile;
    }
    event(event) {
      const command = this.controller.event(event);
      return command ? this.command(command) : void 0;
    }
    command(command) {
      if (command === "host.fullscreen") return command;
      if (command !== "host.mute") this.controller.clear(true);
      if (command === "host.pause") {
        const status = this.game.app.state.status;
        if (isPausableStatus(status)) this.game.paused = !this.game.paused;
        else if (["title", "won", "gameover"].includes(String(status))) this.game.start();
      } else if (command === "host.mute") this.game.muted = !this.game.muted;
      else if (command === "host.start") {
        if (!this.game.key?.("Enter") && this.game.app.state.status !== "playing") this.game.start();
      } else if (command === "host.advance") {
        if (this.game.app.state.status !== "playing") this.game.invoke("advance");
      } else this.game.invoke(command);
    }
    gamepads(pads) {
      return this.controller.gamepads(pads).flatMap((command) => {
        const host = this.command(command);
        return host ? [host] : [];
      });
    }
    sample(dt) {
      return this.controller.sample(dt);
    }
    clear(keepCommands = false) {
      this.controller.clear(keepCommands);
    }
  };

  // src/game_ready.ts
  function beginGameLoading() {
    if (typeof document !== "undefined") document.documentElement.dataset.runeGameState = "loading";
  }
  function markGameReady() {
    if (typeof document === "undefined" || typeof window === "undefined" || document.documentElement.dataset.runeGameState === "ready") return;
    document.documentElement.dataset.runeGameState = "ready";
    if (window.parent !== window) window.parent.postMessage({ type: "rune-game-ready" }, "*");
  }

  // src/input/icons.ts
  var PATHS = {
    fist: '<path d="M7 11V7a1.5 1.5 0 0 1 3 0v3M10 10V6a1.5 1.5 0 0 1 3 0v4M13 10V7a1.5 1.5 0 0 1 3 0v4M16 11V8.5a1.5 1.5 0 0 1 3 0V14a6 6 0 0 1-6 6h-2a5 5 0 0 1-5-5v-2.5A1.5 1.5 0 0 1 7.5 11H9"/>',
    smash: '<path d="M12 3l2.2 4.8L19.5 6l-2.6 4.7L21 14l-5.2.8L14 20l-3.5-3.8L5 17.5l2.2-4.8L3 9.5l5.2-.8L12 3z"/>',
    sword: '<path d="M18.5 3.5L20.5 5.5 10 16l-2.5.5.5-2.5L18.5 3.5zM6.5 14.5l3 3M5 19l2-2"/>',
    fire: '<circle cx="12" cy="12" r="5"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3"/>',
    shield: '<path d="M12 3l7 3v5c0 4.5-3 8.2-7 10-4-1.8-7-5.5-7-10V6l7-3z"/>',
    bolt: '<path d="M13 2L5 13h6l-1 9 9-12h-6l0-8z"/>',
    star: '<path d="M12 3l2.7 5.5 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.8 1-6.1-4.4-4.3 6.1-.9L12 3z"/>',
    jump: '<path d="M12 19V5M6 11l6-6 6 6"/>',
    dash: '<path d="M4 8h9M2 12h13M6 16h9M15 8l5 4-5 4"/>',
    use: '<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2.2" fill="currentColor" stroke="none"/>',
    pause: '<path d="M9 6v12M15 6v12"/>',
    play: '<path d="M8 6l10 6-10 6V6z" fill="currentColor"/>',
    fullscreen: '<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/>',
    weapon: '<path d="M4 7h12l-3-3M20 17H8l3 3M20 7h-2M4 17h2"/>',
    left: '<path d="M15 6l-6 6 6 6"/>',
    right: '<path d="M9 6l6 6-6 6"/>',
    up: '<path d="M6 15l6-6 6 6"/>',
    down: '<path d="M6 9l6 6 6-6"/>',
    cam_left: '<path d="M19 12a7 7 0 0 0-12-4.9L4 10M4 5v5h5"/>',
    cam_right: '<path d="M5 12a7 7 0 0 1 12-4.9L20 10M20 5v5h-5"/>',
    paw: '<circle cx="8" cy="9" r="1.6" fill="currentColor" stroke="none"/><circle cx="12" cy="7" r="1.6" fill="currentColor" stroke="none"/><circle cx="16" cy="9" r="1.6" fill="currentColor" stroke="none"/><path d="M8.5 15.5c0-2 1.6-3.5 3.5-3.5s3.5 1.5 3.5 3.5c0 1.4-1.2 2.5-3.5 2.5s-3.5-1.1-3.5-2.5z"/>',
    skip: '<path d="M5 6l8 6-8 6V6zM17 6v12"/>'
  };
  function escapeAttr(value) {
    return value.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  }
  function renderCustom(spec) {
    if (spec.src) {
      const trimmed = spec.src.trim();
      const lower = trimmed.toLowerCase();
      if (lower.startsWith("javascript:") || lower.startsWith("vbscript:")) return "";
      return `<img class="control-icon-img" src="${escapeAttr(trimmed)}" alt="" aria-hidden="true" draggable="false">`;
    }
    const paths = spec.paths ? spec.paths : spec.path ? [spec.path] : [];
    if (!paths.length) return "";
    const viewBox = escapeAttr(spec.view_box || "0 0 24 24");
    const fill = spec.fill ? "currentColor" : "none";
    const stroke = spec.fill ? "none" : "currentColor";
    const strokeWidth = spec.stroke_width ?? 2;
    const body = paths.map((d) => `<path d="${escapeAttr(d)}"/>`).join("");
    return `<svg class="control-icon" viewBox="${viewBox}" fill="${fill}" stroke="${stroke}" stroke-width="${strokeWidth}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
  }
  function renderTouchIcon(icon, customIcons) {
    if (typeof icon !== "string") return renderCustom(icon);
    const custom = customIcons?.[icon];
    if (custom !== void 0) {
      return typeof custom === "string" ? renderCustom({ path: custom }) : renderCustom(custom);
    }
    const body = PATHS[icon];
    if (!body) return "";
    return `<svg class="control-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
  }

  // src/input/touch.ts
  function mountControlTouch(canvas, controls, profile, options) {
    const surface = canvas.parentElement || canvas;
    const padding = Math.max(0, Math.min(24, Number(canvas.dataset.pixelTouchPadding) || 0));
    const defaultCompact = profile.style === "compact";
    const defaultOpacity = profile.opacity ?? 0.55;
    const style = document.createElement("style");
    style.textContent = `.rune-control-touch{position:absolute;z-index:6;pointer-events:none;display:none;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none;touch-action:none}@media(pointer:coarse),(hover:none){.rune-control-touch{display:block}}.rune-control-touch.is-touch{display:block}.rune-control-touch[hidden]{display:none}.rune-control-touch button{position:absolute;pointer-events:auto;touch-action:none;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none;color:#fff;background:#172c42bb;border:2px solid #efca6a99;border-radius:50%;font:bold 11px ui-monospace,monospace;padding:4px;box-sizing:border-box;min-width:44px;min-height:44px}.rune-control-touch button:focus-visible{outline:3px solid white}.rune-control-touch .control-thumb{position:absolute;left:30%;top:30%;width:40%;height:40%;border-radius:50%;background:#efca6aaa;pointer-events:none}.rune-control-touch button.control-compact{background:transparent;border:0;padding:0;display:flex;align-items:center;justify-content:center}.rune-control-touch .control-badge,.rune-control-touch .control-stick-ring{position:relative;display:flex;align-items:center;justify-content:center;border-radius:50%;background:rgba(12,22,36,.44);border:1.5px solid rgba(255,255,255,.58);box-shadow:0 1px 6px rgba(0,0,0,.35);color:#fff;opacity:var(--control-opacity,.55);pointer-events:none;transition:opacity 90ms ease,transform 90ms ease,background-color 90ms ease}.rune-control-touch .control-badge-label{font:700 9px/1 ui-monospace,monospace;letter-spacing:.3px;pointer-events:none}.rune-control-touch .control-icon,.rune-control-touch .control-icon-img{width:58%;height:58%;display:block;pointer-events:none;object-fit:contain}.rune-control-touch .control-stick-ring .control-thumb{left:29%;top:29%;width:42%;height:42%;background:rgba(255,255,255,.78);box-shadow:0 1px 4px rgba(0,0,0,.35)}.rune-control-touch button.control-compact[data-active="true"] .control-badge,.rune-control-touch button.control-compact[data-active="true"] .control-stick-ring{opacity:min(1,calc(var(--control-opacity,.55) + .35));transform:scale(1.08);background:rgba(24,48,72,.72);border-color:rgba(255,255,255,.92)}`;
    document.head.append(style);
    const overlay2 = document.createElement("div");
    overlay2.className = "rune-control-touch";
    surface.append(overlay2);
    const position = getComputedStyle(surface).position;
    if (position === "static") surface.style.position = "relative";
    const oldTouchAction = canvas.style.touchAction;
    canvas.style.touchAction = "none";
    const hint = document.createElement("div");
    hint.className = "rune-control-rotate";
    hint.setAttribute("role", "status");
    hint.setAttribute("aria-live", "polite");
    const cramped = document.createElement("strong");
    cramped.textContent = "It's cramped in here";
    const rotate = document.createElement("span");
    rotate.textContent = "Please rotate your phone to landscape.";
    hint.append(cramped, rotate);
    surface.append(hint);
    style.textContent += ".rune-control-rotate{position:absolute;z-index:7;top:calc(max(12px,env(safe-area-inset-top)) + 68px);left:50%;transform:translateX(-50%);width:min(300px,calc(100% - 32px));padding:12px;box-sizing:border-box;border:1px solid #627b98;border-radius:8px;background:#142432ed;color:white;text-align:center;font:14px system-ui,sans-serif;pointer-events:none;user-select:none;-webkit-user-select:none}.rune-control-rotate strong,.rune-control-rotate span{display:block}.rune-control-rotate span{margin-top:6px;font-size:12px}.rune-control-rotate[hidden]{display:none!important}";
    const abort = new AbortController();
    function listen(target, name2, fn) {
      target.addEventListener(name2, fn, { signal: abort.signal, passive: false });
    }
    const pointers = /* @__PURE__ */ new Map();
    const occupied = /* @__PURE__ */ new Set();
    const visibility = /* @__PURE__ */ new Map();
    const starters = /* @__PURE__ */ new Map();
    function bind(target, start) {
      starters.set(target, start);
      listen(target, "pointerdown", start);
    }
    function visible(path) {
      if (path === void 0) return true;
      let value = options.state?.();
      for (const key2 of path.split(".")) {
        value = value && typeof value === "object" ? Reflect.get(value, key2) : void 0;
      }
      if (typeof value !== "boolean") throw new Error(`Touch visible must reference boolean state: ${path}`);
      return value;
    }
    function activate(e) {
      e.preventDefault();
      e.stopPropagation();
      options.interact();
      overlay2.classList.add("is-touch");
      canvas.focus({ preventScroll: true });
      if (!options.playing()) {
        if (options.tapToAdvance !== false) options.advance();
        return false;
      }
      if (options.paused()) {
        options.resume();
        return false;
      }
      return true;
    }
    function capture(target, e, pointer) {
      occupied.add(target);
      pointers.set(e.pointerId, pointer);
      if (target !== canvas && target !== surface) target.dataset.active = "true";
      try {
        target.setPointerCapture(e.pointerId);
      } catch {
      }
    }
    function emit(id, input, value, mode, cancel = false) {
      controls.event({ device: "virtual", code: id, source: `touch:${id}`, input, value, mode, cancel });
    }
    function button(label, id, anchor, offset, size) {
      const element = document.createElement("button");
      element.type = "button";
      element.textContent = label;
      element.dataset.controlTouch = id;
      element.setAttribute("aria-label", label);
      const [vertical, horizontal] = anchor.split("-");
      element.style[horizontal] = `max(${offset[0]}px,env(safe-area-inset-${horizontal}))`;
      element.style[vertical] = `max(${offset[1]}px,env(safe-area-inset-${vertical}))`;
      element.style.width = element.style.height = `${size}px`;
      overlay2.append(element);
      return element;
    }
    if (profile.joystick) {
      let move2 = function(e, cancel = false) {
        const rect = stick.getBoundingClientRect(), radius = (compact ? ringSize : rect.width) * 0.36;
        let x = e ? (e.clientX - rect.left - rect.width / 2) / radius : 0;
        let y = e && !horizontalOnly ? -(e.clientY - rect.top - rect.height / 2) / radius : 0;
        const length = Math.hypot(x, y), deadzone = def.deadzone ?? 0.15;
        const strength = Math.min(1, Math.max(0, (length - deadzone) / (1 - deadzone)));
        x = length ? x / length * strength : 0;
        y = length ? y / length * strength : 0;
        thumb.style.transform = e ? `translate(${x * radius}px,${-y * radius}px)` : "";
        if (def.x) emit("stick:x", def.x, x, "value", cancel);
        if (def.y) emit("stick:y", def.y, y, "value", cancel);
        for (const [direction, amount] of [["left", -x], ["right", x], ["up", y], ["down", -y]]) {
          if (def[direction]) emit(`stick:${direction}`, def[direction], amount > 0.35, "button", cancel);
        }
      };
      var move = move2;
      const def = profile.joystick;
      const compact = defaultCompact || def.icon_size !== void 0 || def.hit_size !== void 0 || def.opacity !== void 0;
      const hitSize = def.hit_size ?? def.size ?? (compact ? 104 : 96);
      const ringSize = Math.min(hitSize, def.icon_size ?? Math.round(hitSize * 0.5));
      const stick = button(compact ? "" : "MOVE", "joystick", def.anchor || "bottom-left", def.offset || (compact ? [6, 6] : [12, 12]), hitSize);
      if (def.visible !== void 0) visibility.set(stick, def.visible);
      stick.dataset.gameplay = "true";
      stick.setAttribute("aria-label", "Move joystick");
      const thumb = document.createElement("span");
      thumb.className = "control-thumb";
      if (compact) {
        stick.classList.add("control-compact", "control-stick");
        stick.style.setProperty("--control-opacity", String(def.opacity ?? defaultOpacity));
        const ring = document.createElement("span");
        ring.className = "control-stick-ring";
        ring.style.width = ring.style.height = `${ringSize}px`;
        ring.append(thumb);
        stick.append(ring);
      } else {
        stick.append(thumb);
      }
      const horizontalOnly = !def.up && !def.down && !def.y;
      bind(stick, (e) => {
        if (occupied.has(stick) || !activate(e)) return;
        capture(stick, e, { target: stick, move: move2, end: (cancel) => move2(void 0, cancel) });
        move2(e);
      });
    }
    const compactBadges = /* @__PURE__ */ new Map();
    for (const [index2, def] of (profile.buttons || []).entries()) {
      const compact = defaultCompact || def.icon !== void 0 || def.icon_size !== void 0 || def.hit_size !== void 0 || def.opacity !== void 0;
      const hitSize = def.hit_size ?? def.size ?? (compact ? 64 : 56);
      const label = def.label || def.aria_label || def.id;
      const target = button(compact ? "" : label, def.id, def.anchor || "bottom-right", def.offset || [12 + index2 * (hitSize + 8), 12], hitSize);
      if (def.visible !== void 0) visibility.set(target, def.visible);
      target.classList.add("touch-" + def.id);
      if (def.aria_label) target.setAttribute("aria-label", def.aria_label);
      if (def.input) target.dataset.gameplay = "true";
      if (compact) {
        const iconSize = Math.min(hitSize, def.icon_size ?? Math.round(hitSize * 0.52));
        target.classList.add("control-compact");
        target.style.setProperty("--control-opacity", String(def.opacity ?? defaultOpacity));
        const badge = document.createElement("span");
        badge.className = "control-badge";
        badge.style.width = badge.style.height = `${iconSize}px`;
        if (def.icon) {
          badge.innerHTML = renderTouchIcon(def.icon, profile.icons);
        } else {
          const text = document.createElement("span");
          text.className = "control-badge-label";
          text.textContent = label;
          badge.append(text);
        }
        target.append(badge);
        compactBadges.set(target, badge);
      }
      bind(target, (e) => {
        if (def.command) {
          e.preventDefault();
          e.stopPropagation();
          options.interact();
          canvas.focus({ preventScroll: true });
          if (controls.command(def.command) === "host.fullscreen") options.fullscreen();
          return;
        }
        if (occupied.has(target) || !activate(e)) return;
        let lastX = e.clientX;
        emit(def.id, def.input, true, "button");
        capture(target, e, { target, move: (e2) => {
          if (def.drag_x) emit(`${def.id}:look`, def.drag_x, (e2.clientX - lastX) * 1200 / Math.max(1, canvas.getBoundingClientRect().width) * (profile.look?.sensitivity ?? 1), "delta");
          lastX = e2.clientX;
        }, end: (cancel) => emit(def.id, def.input, false, "button", cancel) });
      });
      target.addEventListener("click", (e) => {
        e.preventDefault();
        e.stopPropagation();
      }, { signal: abort.signal });
    }
    if (padding > 0) {
      let available2 = function(button2) {
        const css = getComputedStyle(button2);
        return !button2.disabled && button2.getClientRects().length > 0 && css.visibility !== "hidden" && css.pointerEvents !== "none";
      }, distance2 = function(button2, x, y) {
        const r = button2.getBoundingClientRect();
        return Math.hypot(Math.max(r.left - x, 0, x - r.right), Math.max(r.top - y, 0, y - r.bottom));
      };
      var available = available2, distance = distance2;
      let assistedClickUntil = 0;
      const guardedTouches = /* @__PURE__ */ new Set();
      document.addEventListener("pointerdown", (e) => {
        assistedClickUntil = 0;
        guardedTouches.delete(e.pointerId);
      }, { signal: abort.signal, capture: true });
      document.addEventListener("pointerup", (e) => {
        assistedClickUntil = guardedTouches.delete(e.pointerId) ? Date.now() + 700 : 0;
      }, { signal: abort.signal, capture: true });
      document.addEventListener("pointercancel", (e) => {
        guardedTouches.delete(e.pointerId);
      }, { signal: abort.signal, capture: true });
      document.addEventListener("click", (e) => {
        if (e.isTrusted && e.detail !== 0 && Date.now() < assistedClickUntil) {
          assistedClickUntil = 0;
          e.preventDefault();
          e.stopImmediatePropagation();
        }
      }, { signal: abort.signal, capture: true });
      surface.addEventListener("pointerdown", (e) => {
        if (!["touch", "pen"].includes(e.pointerType)) return;
        overlay2.classList.add("is-touch");
        const direct = e.target instanceof Element ? e.target.closest("button") : null;
        if (direct) {
          if (starters.has(direct)) {
            guardedTouches.add(e.pointerId);
            e.preventDefault();
          }
          return;
        }
        guardedTouches.add(e.pointerId);
        e.preventDefault();
        e.stopImmediatePropagation();
        let nearest, best = Infinity, center = Infinity;
        for (const button3 of Array.from(surface.querySelectorAll("button"))) {
          if (!available2(button3)) continue;
          const d = distance2(button3, e.clientX, e.clientY), r = button3.getBoundingClientRect();
          const c = Math.hypot(e.clientX - r.left - r.width / 2, e.clientY - r.top - r.height / 2);
          if (d <= padding && (d < best || d === best && c < center)) {
            nearest = button3;
            best = d;
            center = c;
          }
        }
        if (!nearest) return;
        const start = starters.get(nearest);
        if (start) {
          start(e);
          return;
        }
        if (occupied.has(surface)) return;
        const button2 = nearest;
        let inside = true;
        capture(surface, e, {
          target: surface,
          needsOverlay: false,
          move: (p) => {
            inside = distance2(button2, p.clientX, p.clientY) <= padding;
          },
          end: (cancel) => {
            if (!cancel && inside && button2.isConnected && available2(button2)) {
              button2.click();
            }
          }
        });
      }, { signal: abort.signal, capture: true, passive: false });
      const suppress = (e) => {
        e.preventDefault();
      };
      for (const name2 of ["contextmenu", "selectstart", "dragstart", "dblclick", "gesturestart", "gesturechange", "gestureend"]) {
        surface.addEventListener(name2, suppress, { signal: abort.signal, passive: false });
      }
      surface.addEventListener("touchmove", suppress, { signal: abort.signal, passive: false });
      surface.addEventListener("click", (e) => {
        if (!(e.target instanceof Element && e.target.closest("button"))) {
          e.preventDefault();
          e.stopImmediatePropagation();
        }
      }, { signal: abort.signal, capture: true });
    }
    listen(canvas, "pointerdown", (e) => {
      if (!["touch", "pen"].includes(e.pointerType) || occupied.has(canvas)) return;
      if (!activate(e)) return;
      if (profile.tap && !profile.look) {
        if (profile.tap.command) {
          if (controls.command(profile.tap.command) === "host.fullscreen") options.fullscreen();
          return;
        }
        if (profile.tap.input) {
          emit("tap", profile.tap.input, true, "button");
          capture(canvas, e, {
            target: canvas,
            end: (cancel) => emit("tap", profile.tap.input, false, "button", cancel)
          });
        }
        return;
      }
      if (!profile.look) return;
      let lastX = e.clientX, lastY = e.clientY;
      capture(canvas, e, { target: canvas, move: (e2) => {
        emit("aim", profile.look.x, (e2.clientX - lastX) * 1200 / Math.max(1, canvas.getBoundingClientRect().width) * (profile.look.sensitivity ?? 1), "delta");
        lastX = e2.clientX;
        if (profile.look.y) emit("aim:y", profile.look.y, (e2.clientY - lastY) * 1200 / Math.max(1, canvas.getBoundingClientRect().height) * (profile.look.sensitivity ?? 1), "delta");
        lastY = e2.clientY;
      }, end: (cancel) => {
        if (cancel) {
          emit("aim", profile.look.x, 0, "delta", true);
          if (profile.look.y) emit("aim:y", profile.look.y, 0, "delta", true);
        }
      } });
    });
    listen(document, "pointermove", (e) => {
      const pointer = pointers.get(e.pointerId);
      if (pointer) {
        e.preventDefault();
        pointer.move?.(e);
      }
    });
    function end(e) {
      const pointer = pointers.get(e.pointerId);
      if (!pointer) return;
      pointers.delete(e.pointerId);
      occupied.delete(pointer.target);
      delete pointer.target.dataset.active;
      pointer.end(e.type !== "pointerup");
    }
    for (const name2 of ["pointerup", "pointercancel", "lostpointercapture"]) listen(document, name2, end);
    function reset(keepMenu = false) {
      const active2 = [...pointers];
      for (const [id, pointer] of active2) {
        if (keepMenu && pointer.needsOverlay === false) continue;
        pointers.delete(id);
        occupied.delete(pointer.target);
        delete pointer.target.dataset.active;
        pointer.end(true);
        try {
          pointer.target.releasePointerCapture(id);
        } catch {
        }
      }
    }
    function update() {
      const rect = canvas.getBoundingClientRect(), parent2 = surface.getBoundingClientRect();
      Object.assign(overlay2.style, { left: `${rect.left - parent2.left - surface.clientLeft}px`, top: `${rect.top - parent2.top - surface.clientTop}px`, width: `${rect.width}px`, height: `${rect.height}px` });
      overlay2.hidden = !visible(profile.visible);
      for (const element of Array.from(overlay2.querySelectorAll("button"))) {
        element.hidden = element.dataset.gameplay === "true" && !options.playing() || !visible(visibility.get(element));
      }
      for (const [id, pointer] of [...pointers]) {
        if (overlay2.hidden && pointer.needsOverlay !== false || pointer.target.hidden) {
          pointers.delete(id);
          occupied.delete(pointer.target);
          delete pointer.target.dataset.active;
          pointer.end(true);
          try {
            pointer.target.releasePointerCapture(id);
          } catch {
          }
        }
      }
      const expanded = options.expanded?.() || false;
      hint.hidden = !expanded || innerWidth >= innerHeight;
      for (const def of profile.buttons || []) {
        const target = Array.from(overlay2.querySelectorAll("button")).find((b) => b.dataset.controlTouch === def.id);
        const badge = compactBadges.get(target);
        const label = def.label || def.aria_label || def.id;
        if (def.command === "host.pause") {
          const isPaused = options.paused();
          target.setAttribute("aria-label", isPaused ? "Resume game" : def.aria_label || label);
          if (badge && def.icon) {
            const desiredKey = isPaused ? "__play" : "__pause";
            if (badge.dataset.icon !== desiredKey) {
              badge.dataset.icon = desiredKey;
              badge.innerHTML = renderTouchIcon(isPaused ? "play" : def.icon, profile.icons);
            }
          } else if (!badge) {
            target.textContent = isPaused ? "RESUME" : label;
          }
        }
        if (def.command === "host.fullscreen" && !badge) target.textContent = expanded ? "EXIT" : label;
      }
    }
    const resize = new ResizeObserver(update);
    resize.observe(canvas);
    resize.observe(surface);
    update();
    return { reset, update, dispose() {
      reset();
      abort.abort();
      resize.disconnect();
      overlay2.remove();
      hint.remove();
      style.remove();
      canvas.style.touchAction = oldTouchAction;
      if (position === "static") surface.style.position = "";
    } };
  }

  // src/input/browser.ts
  function mountControls(canvas, controls, options) {
    const abort = new AbortController();
    let lastTouch = 0;
    const send = (event) => {
      if (controls.event(event) === "host.fullscreen") options.fullscreen();
    };
    function listen(target, name2, handler) {
      target.addEventListener(name2, handler, { signal: abort.signal });
    }
    listen(canvas, "keydown", (e) => {
      options.interact();
      if (Object.prototype.hasOwnProperty.call(controls.profile.keys, e.code) || Object.prototype.hasOwnProperty.call(controls.profile.commands, e.code)) e.preventDefault();
      if (options.paused() && !e.repeat && options.menuKey?.(e.code)) return;
      if (!options.playing() && !controls.profile.commands[e.code]) {
        if (!e.repeat && options.menuKey?.(e.code)) return;
        const binding = controls.profile.keys[e.code];
        const input = typeof binding === "string" ? binding : binding?.input;
        if (input && options.advanceInputs?.includes(input)) {
          if (!e.repeat) options.advance();
          return;
        }
      }
      send({ device: "keyboard", code: e.code, value: true });
    });
    listen(document, "keyup", (e) => send({ device: "keyboard", code: e.code, value: false }));
    const mouseCode = (button) => ["Left", "Middle", "Right", "Back", "Forward"][button];
    listen(canvas, "mousedown", (e) => {
      if (Date.now() - lastTouch < 700 || !options.playing()) return;
      options.interact();
      canvas.focus();
      const code = mouseCode(e.button);
      if (code) send({ device: "mouse", code, value: true });
    });
    listen(document, "mouseup", (e) => {
      const code = mouseCode(e.button);
      if (code) send({ device: "mouse", code, value: false });
    });
    listen(canvas, "contextmenu", (e) => {
      if (controls.profile.mouse.Right) e.preventDefault();
    });
    listen(document, "mousemove", (e) => {
      if (!options.playing() || options.paused()) return;
      const lock = document.pointerLockElement;
      const focused = document.activeElement === canvas;
      const canvasLook = options.unlockedCanvasLook?.() && !lock && focused && e.target === canvas;
      if (options.lockedMouse ? lock !== canvas && !canvasLook : !focused) return;
      send({ device: "mouse", code: "MoveX", value: e.movementX });
      send({ device: "mouse", code: "MoveY", value: e.movementY });
    });
    canvas.addEventListener("wheel", (e) => {
      if (document.activeElement !== canvas || !options.playing()) return;
      if (controls.profile.mouse.WheelX || controls.profile.mouse.WheelY) e.preventDefault();
      const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? canvas.clientHeight : 1;
      send({ device: "mouse", code: "WheelX", value: e.deltaX * unit });
      send({ device: "mouse", code: "WheelY", value: e.deltaY * unit });
    }, { signal: abort.signal, passive: false });
    const touch = controls.profile.touch && controls.profile.touch.enabled !== false ? mountControlTouch(canvas, controls, controls.profile.touch, {
      ...options,
      interact() {
        lastTouch = Date.now();
        options.interact();
      }
    }) : void 0;
    function clear(keepCommands = false) {
      touch?.reset(keepCommands);
      controls.clear(keepCommands);
    }
    listen(canvas, "blur", () => clear());
    listen(window, "blur", () => clear());
    listen(document, "visibilitychange", () => {
      if (document.hidden) clear();
    });
    return {
      clear,
      recentTouch: () => Date.now() - lastTouch < 700,
      update() {
        touch?.update();
      },
      sample(dt) {
        let pads = [];
        try {
          if (document.hasFocus() && document.activeElement === canvas) pads = navigator.getGamepads ? Array.from(navigator.getGamepads()) : [];
        } catch {
        }
        for (const command of controls.gamepads(pads)) if (command === "host.fullscreen") options.fullscreen();
        return controls.sample(dt);
      },
      dispose() {
        clear();
        touch?.dispose();
        abort.abort();
      }
    };
  }

  // src/storage.ts
  var persistent = false;
  function storageIsPersistent() {
    return persistent;
  }
  var native = () => globalThis;
  var memoryStorage = {};
  function browserStorage() {
    try {
      return typeof window !== "undefined" ? window.localStorage : null;
    } catch {
      return null;
    }
  }
  function getStorageItem(key2) {
    try {
      const store = browserStorage();
      const val = native().__runeStoreGet ? native().__runeStoreGet(key2) : store?.getItem(key2);
      persistent = !!native().__runeStoreGet || !!store;
      if (val != null) return val;
    } catch {
    }
    return Object.prototype.hasOwnProperty.call(memoryStorage, key2) ? memoryStorage[key2] : null;
  }
  function setStorageItem(key2, val) {
    memoryStorage[key2] = val;
    try {
      const store = browserStorage();
      if (native().__runeStoreSet) native().__runeStoreSet(key2, val);
      else store?.setItem(key2, val);
      persistent = !!native().__runeStoreSet || !!store;
    } catch {
      persistent = false;
    }
  }
  function removeStorageItem(key2) {
    delete memoryStorage[key2];
    try {
      if (native().__runeStoreRemove) native().__runeStoreRemove(key2);
      else browserStorage()?.removeItem(key2);
    } catch {
    }
  }
  function clearStorage() {
    for (const k of Object.keys(memoryStorage)) {
      delete memoryStorage[k];
    }
    try {
      browserStorage()?.clear();
    } catch {
    }
  }
  function hasStorageItem(key2) {
    return getStorageItem(key2) !== null;
  }

  // src/pixel/persistence.ts
  function restore(defaults, saved) {
    if (Array.isArray(defaults)) return Array.isArray(saved) && saved.length <= 128 && saved.every((v) => typeof v === typeof defaults[0]) ? saved.slice() : defaults.slice();
    if (defaults && typeof defaults === "object") return Object.fromEntries(Object.keys(defaults).map((key2) => [key2, restore(defaults[key2], saved?.[key2])]));
    return typeof defaults === typeof saved && (typeof saved !== "number" || Number.isSafeInteger(saved)) ? saved : defaults;
  }
  var GameSave = class {
    constructor(config) {
      this.config = config;
      this.status = "session";
      this.previous = "";
      this.elapsed = 0;
      if (config.interval_ticks !== void 0 && (!Number.isInteger(config.interval_ticks) || config.interval_ticks < 1 || config.interval_ticks > 3600)) {
        throw new Error("Persistence interval_ticks must be an integer from 1 to 3600");
      }
      if (config.revision !== void 0 && !/^[A-Za-z_]\w*$/.test(config.revision)) {
        throw new Error("Persistence revision must name a state field");
      }
    }
    load(defaults) {
      const raw = getStorageItem("rune-pixel-" + this.config.key);
      if (!raw) return defaults;
      try {
        if (raw.length > 16384) throw new Error("Save too large");
        const data = JSON.parse(raw);
        if (data.version !== 1 || !data.data || typeof data.data !== "object") throw new Error("Unknown save format");
        return restore(defaults, data.data);
      } catch {
        this.status = "recovered";
        return defaults;
      }
    }
    tick(value, revision) {
      this.checkRevision(revision);
      if (++this.elapsed >= (this.config.interval_ticks ?? 1)) this.flush(value, revision);
    }
    persist(state, immediate = true) {
      const revision = this.config.revision ? state[this.config.revision] : void 0;
      if (revision !== void 0 && typeof revision !== "number") throw new Error("Persistence revision must be a number");
      if (immediate) this.flush(state[this.config.state], revision);
      else this.tick(state[this.config.state], revision);
    }
    checkRevision(revision) {
      if (this.config.revision !== void 0 && (typeof revision !== "number" || !Number.isSafeInteger(revision) || revision < 0)) throw new Error("Persistence revision must be a nonnegative safe integer");
    }
    flush(value, revision) {
      this.checkRevision(revision);
      this.elapsed = 0;
      if (this.config.revision !== void 0 && value === this.previousValue && revision === this.previousRevision) return;
      const json = JSON.stringify({ version: 1, data: value });
      this.previousValue = value;
      this.previousRevision = revision;
      if (json === this.previous) return;
      setStorageItem("rune-pixel-" + this.config.key, json);
      this.previous = json;
      if (this.status !== "recovered") this.status = storageIsPersistent() ? "saved" : "session";
    }
  };

  // src/context.ts
  var _ctx = null;
  function currentContext() {
    return _ctx;
  }
  function ctx() {
    if (!_ctx) throw new Error("RuneWeb context not initialized \u2014 call boot() first");
    return _ctx;
  }
  function withContext(context, run) {
    const previous = _ctx;
    _ctx = context;
    try {
      return run();
    } finally {
      _ctx = previous;
    }
  }

  // src/equality.ts
  function strictEqual(a, b) {
    if (a === b) return true;
    if (a == null || b == null) return a == null && b == null;
    if (typeof a !== "object" || typeof b !== "object") return false;
    if (Array.isArray(a) || Array.isArray(b))
      return Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((value, i) => strictEqual(value, b[i]));
    const left = a, right = b;
    const keys2 = Object.keys(left);
    return keys2.length === Object.keys(right).length && keys2.every((key2) => Object.prototype.hasOwnProperty.call(right, key2) && strictEqual(left[key2], right[key2]));
  }

  // src/ownership.ts
  var ownedValues = /* @__PURE__ */ new WeakSet();
  var reactiveTargets = /* @__PURE__ */ new WeakMap();
  function ownValue(value) {
    ownedValues.add(value);
    return value;
  }
  function rawValue(value) {
    if (value && typeof value === "object") return reactiveTargets.get(value) ?? value;
    return value;
  }

  // src/pixel3d/entities.ts
  var active;
  var groups = /* @__PURE__ */ new WeakMap();
  var ownedEntities = /* @__PURE__ */ new WeakSet();
  var movementSequence = 0;
  var movementLog = Array(4096);
  function ownEntity(value, importedEntities) {
    value = rawValue(value);
    if (!value || typeof value !== "object" || Array.isArray(value)) throw new Error("entity_group expects entity objects");
    if (ownedEntities.has(value)) return value;
    const known = importedEntities.get(value);
    if (known) return known;
    const raw = { ...value };
    const proxy = new Proxy(raw, {
      set: (target, key2, next2) => {
        Reflect.set(target, key2, next2);
        if (["x", "y", "z", "visible", "scale"].includes(String(key2))) entityMoved(proxy);
        return true;
      },
      deleteProperty: (target, key2) => {
        Reflect.deleteProperty(target, key2);
        entityMoved(proxy);
        return true;
      },
      defineProperty: () => {
        throw new Error("Entity descriptors cannot be redefined");
      }
    });
    ownValue(proxy);
    ownedEntities.add(proxy);
    importedEntities.set(value, proxy);
    return proxy;
  }
  function entityGroup(values = []) {
    values = rawValue(values);
    if (!Array.isArray(values) || values.length > 1e6) throw new Error("entity_group needs an array");
    if (groups.has(values)) return values;
    const importedEntities = /* @__PURE__ */ new WeakMap();
    const target = values.map((value) => ownEntity(value, importedEntities));
    const proxy = new Proxy(target, {
      set: (array, key2, value) => {
        if (key2 === "length") {
          if (!Number.isInteger(value) || value < 0 || value > array.length) throw new Error("Grow entity groups with push or indexed writes");
          Reflect.set(array, key2, value);
        } else if (typeof key2 === "string" && /^\d+$/.test(key2)) {
          const i = Number(key2);
          if (i > array.length || i >= 1e6) throw new Error("Entity group indices must be contiguous");
          Reflect.set(array, key2, ownEntity(value, importedEntities));
        } else throw new Error("Invalid entity group property");
        entitiesChanged(proxy);
        return true;
      },
      deleteProperty: (array, key2) => {
        Reflect.deleteProperty(array, key2);
        entitiesChanged(proxy);
        return true;
      },
      defineProperty: () => {
        throw new Error("Entity group descriptors cannot be redefined");
      }
    });
    ownValue(proxy);
    groups.set(proxy, { version: 0, indices: /* @__PURE__ */ new Map() });
    return proxy;
  }
  var session = () => ({ indices: /* @__PURE__ */ new Map(), members: /* @__PURE__ */ new Map() });
  function withEntityQueries(run) {
    const previous = active, current = previous ?? session();
    active = current;
    try {
      return run();
    } finally {
      if (!previous) {
        current.indices.clear();
        current.members.clear();
      }
      active = previous;
    }
  }
  var EntityIndex = class {
    constructor(source, dimensions, owner) {
      this.source = source;
      this.dimensions = dimensions;
      this.owner = owner;
      this.buckets = /* @__PURE__ */ new Map();
      this.rows = /* @__PURE__ */ new Map();
      this.positions = /* @__PURE__ */ new Map();
      this.scales = /* @__PURE__ */ new Map();
      this.maxScale = 1;
      this.dirty = false;
      this.revision = 0;
      this.rebuild();
    }
    key(x, y, z) {
      return `${Math.floor(x / 16)},${Math.floor(y / 16)},${this.dimensions === 3 ? Math.floor(z / 16) : 0}`;
    }
    rebuild() {
      this.buckets.clear();
      this.rows.clear();
      this.positions.clear();
      this.scales.clear();
      this.maxScale = 1;
      this.dirty = false;
      this.source.forEach((entity, i) => {
        if (!entity || typeof entity !== "object") throw new Error("nearby expects entity objects");
        const positions = this.positions.get(entity) ?? [];
        positions.push(i);
        this.positions.set(entity, positions);
        if (this.owner) {
          const memberships = this.owner.members.get(entity) ?? /* @__PURE__ */ new Set();
          memberships.add(this);
          this.owner.members.set(entity, memberships);
        }
        this.place(i, entity);
      });
      this.revision = movementSequence;
    }
    place(i, entity) {
      if (entity.visible === false) return;
      const x = entity.x, y = entity.y, z = this.dimensions === 3 ? entity.z ?? 0 : 0;
      if (![x, y, z].every(Number.isFinite)) throw new Error("nearby entity coordinates must be finite");
      const key2 = this.key(x, y, z), bucket = this.buckets.get(key2) ?? /* @__PURE__ */ new Set();
      bucket.add(i);
      this.buckets.set(key2, bucket);
      const scale = Number.isFinite(entity.scale) && entity.scale > 0 ? entity.scale : 1;
      this.scales.set(scale, (this.scales.get(scale) ?? 0) + 1);
      this.maxScale = Math.max(this.maxScale, scale);
      this.rows.set(i, { entity, key: key2, x, y, z, scale });
    }
    move(entity) {
      if (this.dirty) return;
      for (const i of this.positions.get(entity) ?? []) {
        const row = this.rows.get(i);
        if (row) {
          const bucket = this.buckets.get(row.key);
          bucket.delete(i);
          if (!bucket.size) this.buckets.delete(row.key);
          this.rows.delete(i);
          const count = this.scales.get(row.scale) - 1;
          if (count) this.scales.set(row.scale, count);
          else this.scales.delete(row.scale);
          if (row.scale === this.maxScale && !count) {
            this.maxScale = 1;
            for (const scale of this.scales.keys()) this.maxScale = Math.max(this.maxScale, scale);
          }
        }
        this.place(i, entity);
      }
    }
    query(origin, radius, padding = 0) {
      if (this.dirty) this.rebuild();
      if (!this.owner && this.revision !== movementSequence) {
        if (movementSequence - this.revision > movementLog.length) this.rebuild();
        else {
          const changed = /* @__PURE__ */ new Set();
          for (let version = this.revision + 1; version <= movementSequence; version++) changed.add(movementLog[version % movementLog.length].entity);
          for (const entity of changed) if (this.positions.has(entity)) this.move(entity);
          this.revision = movementSequence;
        }
      }
      radius += padding * this.maxScale;
      const minX = Math.floor((origin.x - radius) / 16), maxX = Math.floor((origin.x + radius) / 16);
      const minY = Math.floor((origin.y - radius) / 16), maxY = Math.floor((origin.y + radius) / 16);
      const minZ = this.dimensions === 3 ? Math.floor((origin.z - radius) / 16) : 0, maxZ = this.dimensions === 3 ? Math.floor((origin.z + radius) / 16) : 0;
      const matches = [];
      const inside = (row) => Math.hypot(row.x - origin.x, row.y - origin.y, this.dimensions === 3 ? row.z - origin.z : 0) <= radius;
      if ((maxX - minX + 1) * (maxY - minY + 1) * (maxZ - minZ + 1) > this.rows.size * 2) {
        for (const [i, row] of this.rows) if (inside(row)) matches.push(i);
      } else for (let z = minZ; z <= maxZ; z++) for (let y = minY; y <= maxY; y++) for (let x = minX; x <= maxX; x++) {
        for (const i of this.buckets.get(`${x},${y},${z}`) ?? []) if (inside(this.rows.get(i))) matches.push(i);
      }
      matches.sort((a, b) => a - b);
      return matches.map((i) => this.source[i]);
    }
  };
  function nearby(source, origin, radius) {
    return query(source, origin, radius);
  }
  function nearbyForRender(source, origin, radius, padding) {
    return query(source, origin, radius, padding);
  }
  function query(source, origin, radius, padding = 0) {
    source = rawValue(source);
    if (!Array.isArray(source) || source.length > 1e6 || !origin || typeof origin !== "object" || typeof radius !== "number" || !Number.isFinite(radius) || radius < 0) throw new Error("nearby needs a collection, position and finite nonnegative radius");
    const point = origin, dimensions = point.z === void 0 ? 2 : 3;
    if (![point.x, point.y, ...dimensions === 3 ? [point.z] : []].every(Number.isFinite)) throw new Error("nearby origin must have finite coordinates");
    const group = groups.get(source);
    if (group) {
      let indexed = group.indices.get(dimensions);
      if (!indexed || indexed.version !== group.version) {
        indexed = { version: group.version, index: new EntityIndex(source, dimensions) };
        group.indices.set(dimensions, indexed);
      }
      return indexed.index.query(point, radius, padding);
    }
    const owner = active;
    if (!owner) return new EntityIndex(source, dimensions).query(point, radius, padding);
    const indices = owner.indices.get(source) ?? /* @__PURE__ */ new Map();
    let index2 = indices.get(dimensions);
    if (!index2) {
      index2 = new EntityIndex(source, dimensions, owner);
      indices.set(dimensions, index2);
      owner.indices.set(source, indices);
    }
    return index2.query(point, radius, padding);
  }
  function entityMoved(value) {
    if (value && typeof value === "object" && ownedEntities.has(value)) {
      movementSequence++;
      movementLog[movementSequence % movementLog.length] = { version: movementSequence, entity: value };
    }
    if (value && typeof value === "object") for (const index2 of active?.members.get(value) ?? []) index2.move(value);
  }
  function entitiesChanged(value) {
    if (value && typeof value === "object") {
      const group = groups.get(value);
      if (group) group.version++;
    }
    if (Array.isArray(value)) for (const index2 of active?.indices.get(value)?.values() ?? []) index2.dirty = true;
  }

  // src/rune_fmt.ts
  var WORD_START_RE = /^[\p{L}\p{N}_$"'`]/u;
  var IDENT_CHAR_RE = /^[\p{L}\p{N}_$]$/u;
  var INDEX_PREV_END_RE = /[\p{L}\p{N}_\])]$/u;
  var TWO_CHAR_OPS = /* @__PURE__ */ new Set([
    "==",
    "!=",
    "<=",
    ">=",
    "&&",
    "||",
    "+=",
    "-=",
    "*=",
    "/=",
    "++",
    "--",
    "=>",
    "??",
    "?."
  ]);
  var ASSIGN_OPS = /* @__PURE__ */ new Set(["=", "+=", "-=", "*=", "/="]);
  var SPACED_OPS = /* @__PURE__ */ new Set([
    "=",
    "===",
    "!==",
    "==",
    "!=",
    "<=",
    ">=",
    "<",
    ">",
    "&&",
    "||",
    "?",
    "+",
    "-",
    "*",
    "/",
    "%"
  ]);
  var UNARY_PREV = /* @__PURE__ */ new Set(["", "(", "[", "{", ",", ":", "=", "?", "+", "-", "*", "/"]);
  function charLen(s) {
    let n = 0;
    for (const _ of s) n++;
    return n;
  }
  function splitRustLines(source) {
    if (source.length === 0) return [];
    const lines = source.split(/\r?\n/);
    if (source.endsWith("\n")) lines.pop();
    return lines;
  }
  function expressionTokens(source) {
    const tokens2 = [];
    let i = 0;
    const len = source.length;
    while (i < len) {
      const ch = source[i];
      if (/\s/.test(ch)) {
        i++;
        continue;
      }
      const start = i;
      let end = i + 1;
      if (ch === '"' || ch === "'" || ch === "`") {
        let escaped = false;
        i++;
        while (i < len) {
          const next2 = source[i];
          i++;
          end = i;
          if (escaped) {
            escaped = false;
          } else if (next2 === "\\") {
            escaped = true;
          } else if (next2 === ch) {
            break;
          }
        }
        tokens2.push({ text: source.slice(start, end), start, end });
        continue;
      }
      if (ch >= "0" && ch <= "9" || ch === "." && i + 1 < len && source[i + 1] >= "0" && source[i + 1] <= "9") {
        if (ch === "0" && end < len && /[xXbBoO]/.test(source[end])) {
          end++;
          while (end < len && /[0-9a-fA-F_]/.test(source[end])) end++;
        } else {
          while (end < len && source[end] >= "0" && source[end] <= "9") end++;
          if (ch !== "." && end < len && source[end] === ".") {
            end++;
            while (end < len && source[end] >= "0" && source[end] <= "9") end++;
          }
          if (end < len && (source[end] === "e" || source[end] === "E")) {
            end++;
            if (end < len && (source[end] === "+" || source[end] === "-")) end++;
            while (end < len && source[end] >= "0" && source[end] <= "9") end++;
          }
        }
        i = end;
        tokens2.push({ text: source.slice(start, end), start, end });
        continue;
      }
      if (IDENT_CHAR_RE.test(ch)) {
        while (end < len && IDENT_CHAR_RE.test(source[end])) end++;
        i = end;
        tokens2.push({ text: source.slice(start, end), start, end });
        continue;
      }
      if (i + 1 < len && TWO_CHAR_OPS.has(source.slice(i, i + 2))) {
        end = i + 2;
        if (source[end] === "=" && /^[=!]=$/.test(source.slice(i, end))) end++;
      }
      i = end;
      tokens2.push({ text: source.slice(start, end), start, end });
    }
    return tokens2;
  }
  function expressionDepth(source) {
    let depth = 0;
    for (const tok of expressionTokens(source)) {
      if (tok.text === "{" || tok.text === "[" || tok.text === "(") depth++;
      else if (tok.text === "}" || tok.text === "]" || tok.text === ")") depth--;
    }
    return depth;
  }
  function topLevelTernaryTokens(tokens2) {
    let depth = 0;
    let questions = 0;
    let colons = 0;
    for (const tok of tokens2) {
      if (tok.text === "(" || tok.text === "[" || tok.text === "{") depth++;
      else if (tok.text === ")" || tok.text === "]" || tok.text === "}") depth--;
      else if (tok.text === "?" && depth === 0) questions++;
      else if (tok.text === ":" && depth === 0) colons++;
    }
    return [questions, colons];
  }
  function leadingWhitespaceCount(line) {
    let count = 0;
    for (const ch of line) {
      if (/\s/.test(ch)) count++;
      else break;
    }
    return count;
  }
  function collectLogicContinuation(line, lines, cursor2) {
    const indent = leadingWhitespaceCount(line);
    const trimmed = line.trim();
    if (trimmed.startsWith("#")) return line;
    const isIf = trimmed.startsWith("if ");
    const initTokens = expressionTokens(trimmed);
    const isAssignment = initTokens.some((t) => ASSIGN_OPS.has(t.text));
    if (!isIf && !isAssignment) return line;
    let current = line;
    let continued = false;
    while (true) {
      const tokens2 = expressionTokens(current);
      const last = tokens2.length > 0 ? tokens2[tokens2.length - 1].text : "";
      const [questions, colons] = topLevelTernaryTokens(tokens2);
      const pendingTernary = questions > colons;
      const depth = expressionDepth(current);
      const headerComplete = isIf && last === ":" && depth === 0 && colons > questions;
      if (headerComplete) break;
      const required = ASSIGN_OPS.has(last) || last === "||" || last === "&&" || last === "?" || last === ":" && questions > 0 && colons <= questions || isIf && depth > 0 || continued && depth > 0;
      const next2 = cursor2.idx < lines.length ? lines[cursor2.idx] : void 0;
      const nextText = next2 !== void 0 ? next2.trim() : "";
      const startsOperator = nextText.startsWith("||") || nextText.startsWith("&&") || nextText.startsWith("?") && !nextText.startsWith("??") || pendingTernary && nextText.startsWith(":");
      if (!required && !startsOperator) break;
      const valid = next2 !== void 0 && nextText.length > 0 && !nextText.startsWith("#") && leadingWhitespaceCount(next2) > indent;
      if (!valid) break;
      current += " " + nextText;
      cursor2.idx++;
      continued = true;
    }
    return current;
  }
  function assignmentIndex(line) {
    let quoted = false;
    let escaped = false;
    for (let i = 0; i < line.length; i++) {
      const ch = line[i];
      if (escaped) {
        escaped = false;
        continue;
      }
      if (quoted && ch === "\\") {
        escaped = true;
        continue;
      }
      if (ch === '"') quoted = !quoted;
      if (!quoted && ch === "=") return i;
    }
    return -1;
  }
  function compactExpression(source) {
    const tokens2 = expressionTokens(source);
    let result = "";
    let previousWord = false;
    let previous = "";
    for (const tok of tokens2) {
      const text = tok.text;
      const word = WORD_START_RE.test(text);
      if (word && previousWord && !result.endsWith(" ")) {
        result += " ";
      }
      const unary = (text === "+" || text === "-") && UNARY_PREV.has(previous);
      if (SPACED_OPS.has(text) && !unary) {
        if (result.length > 0 && !result.endsWith(" ")) result += " ";
        result += text + " ";
      } else {
        result += text;
        if (text === "," || text === ":") result += " ";
      }
      previousWord = word;
      previous = text;
    }
    return result.trimEnd();
  }
  function formatControlExpression(line, width, newline) {
    const indent = leadingWhitespaceCount(line);
    const text = line.trim();
    if (text.startsWith("#")) return null;
    const isIf = text.startsWith("if ") && text.endsWith(":");
    let compact = compactExpression(text);
    if (isIf && !compact.startsWith("if ")) {
      compact = compact.slice(0, 2) + " " + compact.slice(2);
    }
    if (indent + charLen(compact) <= width) return null;
    const tokens2 = expressionTokens(compact);
    const assignIdx = tokens2.findIndex((t) => ASSIGN_OPS.has(t.text));
    if (!isIf && assignIdx < 0) return null;
    let depth = 0;
    let pending = 0;
    const breaks = [];
    for (let i = 0; i < tokens2.length; i++) {
      const tok = tokens2[i];
      if (tok.text === "(" || tok.text === "[" || tok.text === "{") {
        depth++;
      } else if (tok.text === ")" || tok.text === "]" || tok.text === "}") {
        depth--;
      } else if (tok.text === "?" && depth === 0 && !isIf && assignIdx >= 0 && i > assignIdx) {
        pending++;
        breaks.push(tok);
      } else if (tok.text === ":" && depth === 0 && pending > 0) {
        pending--;
        breaks.push(tok);
      } else if ((tok.text === "||" || tok.text === "&&") && depth === 0 && isIf) {
        breaks.push(tok);
      }
    }
    if (breaks.length === 0) {
      if (assignIdx < 0 || isIf) return null;
      const op = tokens2[assignIdx];
      const rhs = compact.slice(op.end).trim();
      if (!rhs || indent + 4 + charLen(rhs) > width) return null;
      return " ".repeat(indent) + compact.slice(0, op.end) + newline + " ".repeat(indent + 4) + rhs;
    }
    let result = " ".repeat(indent);
    let start = 0;
    for (const tok of breaks) {
      result += compact.slice(start, tok.start).trim();
      result += newline + " ".repeat(indent + 4);
      start = tok.start;
    }
    result += compact.slice(start).trim();
    return result;
  }
  function formatExpression(source, indent, prefix, width, newline) {
    const compact = compactExpression(source);
    if (prefix + charLen(compact) <= width) return compact;
    const tokens2 = expressionTokens(compact);
    const openIdx = tokens2.findIndex((tok, i) => {
      if (tok.text === "{" || tok.text === "(") return true;
      if (tok.text === "[") {
        return i === 0 || !INDEX_PREV_END_RE.test(tokens2[i - 1].text);
      }
      return false;
    });
    if (openIdx < 0) return compact;
    const start = tokens2[openIdx].start;
    let depth = 0;
    const entries = [];
    let entryStart = start + 1;
    let closePos = -1;
    for (let i = openIdx; i < tokens2.length; i++) {
      const tok = tokens2[i];
      if (tok.text === "{" || tok.text === "[" || tok.text === "(") {
        depth++;
      } else if (tok.text === "}" || tok.text === "]" || tok.text === ")") {
        depth--;
        if (depth === 0) {
          entries.push(compact.slice(entryStart, tok.start).trim());
          closePos = tok.start;
          break;
        }
      } else if (tok.text === "," && depth === 1) {
        entries.push(compact.slice(entryStart, tok.start).trim());
        entryStart = tok.start + 1;
      }
    }
    if (closePos < 0 || entries.every((e) => e.length === 0)) return compact;
    if (entries.length === 1 && tokens2[openIdx].text === "(" && !formatExpression(entries[0], indent + 4, indent + 4, width, newline).includes("\n")) {
      return compact;
    }
    let result = compact.slice(0, start + 1) + newline;
    for (let i = 0; i < entries.length; i++) {
      result += " ".repeat(indent + 4);
      result += formatExpression(entries[i], indent + 4, indent + 4, width, newline);
      if (i + 1 < entries.length) result += ",";
      result += newline;
    }
    result += " ".repeat(indent) + compact.slice(closePos);
    return result;
  }
  function parseJsonLiteral(source) {
    let pos = 0;
    const len = source.length;
    let sawEof = false;
    const skipWs2 = () => {
      while (pos < len && (source[pos] === " " || source[pos] === "	" || source[pos] === "\n" || source[pos] === "\r")) {
        pos++;
      }
    };
    const fail = (eof) => {
      if (eof) sawEof = true;
      return null;
    };
    const parseString = () => {
      if (pos >= len) return fail(true);
      if (source[pos] !== '"') return fail(false);
      const start = pos;
      pos++;
      while (pos < len) {
        const ch = source[pos];
        if (ch === "\\") {
          pos += 2;
          if (pos > len) return fail(true);
          continue;
        }
        if (ch === '"') {
          pos++;
          try {
            return JSON.parse(source.slice(start, pos));
          } catch {
            return fail(false);
          }
        }
        if (ch < " ") return fail(false);
        pos++;
      }
      return fail(true);
    };
    const parseValue = () => {
      skipWs2();
      if (pos >= len) return fail(true);
      const ch = source[pos];
      if (ch === "{") {
        pos++;
        const fields2 = [];
        skipWs2();
        if (pos >= len) return fail(true);
        if (source[pos] === "}") {
          pos++;
          return { kind: "object", fields: fields2 };
        }
        while (true) {
          skipWs2();
          if (pos >= len) return fail(true);
          const key2 = parseString();
          if (key2 === null) return null;
          skipWs2();
          if (pos >= len) return fail(true);
          if (source[pos] !== ":") return fail(false);
          pos++;
          const val2 = parseValue();
          if (val2 === null) return null;
          fields2.push([key2, val2]);
          skipWs2();
          if (pos >= len) return fail(true);
          if (source[pos] === ",") {
            pos++;
            continue;
          }
          if (source[pos] === "}") {
            pos++;
            return { kind: "object", fields: fields2 };
          }
          return fail(false);
        }
      }
      if (ch === "[") {
        pos++;
        const items = [];
        skipWs2();
        if (pos >= len) return fail(true);
        if (source[pos] === "]") {
          pos++;
          return { kind: "array", items };
        }
        while (true) {
          const val2 = parseValue();
          if (val2 === null) return null;
          items.push(val2);
          skipWs2();
          if (pos >= len) return fail(true);
          if (source[pos] === ",") {
            pos++;
            continue;
          }
          if (source[pos] === "]") {
            pos++;
            return { kind: "array", items };
          }
          return fail(false);
        }
      }
      if (ch === '"') {
        const s = parseString();
        if (s === null) return null;
        return { kind: "scalar", value: s };
      }
      if (source.startsWith("true", pos)) {
        pos += 4;
        return { kind: "scalar", value: true };
      }
      if (source.startsWith("false", pos)) {
        pos += 5;
        return { kind: "scalar", value: false };
      }
      if (source.startsWith("null", pos)) {
        pos += 4;
        return { kind: "scalar", value: null };
      }
      if (ch === "-" || ch >= "0" && ch <= "9") {
        const match = /^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?/.exec(source.slice(pos));
        if (!match) return fail(false);
        pos += match[0].length;
        const num = Number(match[0]);
        if (!Number.isFinite(num)) return fail(false);
        return { kind: "scalar", value: num };
      }
      return fail(false);
    };
    const val = parseValue();
    if (val === null) return { ok: false, eof: sawEof };
    skipWs2();
    if (pos !== len) return { ok: false, eof: false };
    return { ok: true, eof: false, value: val };
  }
  function isWrappableLiteral(lit) {
    if (lit.kind === "object") return true;
    if (lit.kind === "array") {
      return lit.items.some((item) => item.kind === "object" || item.kind === "array");
    }
    return false;
  }
  function compactLiteral(lit) {
    if (lit.kind === "object") {
      return "{" + lit.fields.map(([k, v]) => `${JSON.stringify(k)}:${compactLiteral(v)}`).join(",") + "}";
    }
    if (lit.kind === "array") {
      return "[" + lit.items.map(compactLiteral).join(",") + "]";
    }
    return JSON.stringify(lit.value);
  }
  function formatLiteral(lit, indent, prefixWidth, lineWidth, newline) {
    const compact = compactLiteral(lit);
    if (prefixWidth + charLen(compact) + 1 <= lineWidth) return compact;
    let open2;
    let close;
    let entries;
    if (lit.kind === "object") {
      open2 = "{";
      close = "}";
      entries = lit.fields.map(([k, v]) => [`${JSON.stringify(k)}: `, v]);
    } else if (lit.kind === "array") {
      open2 = "[";
      close = "]";
      entries = lit.items.map((v) => ["", v]);
    } else {
      return compact;
    }
    if (entries.length === 0) return compact;
    let output = open2 + newline;
    for (let i = 0; i < entries.length; i++) {
      const [prefix, value] = entries[i];
      output += " ".repeat(indent + 4);
      output += prefix;
      output += formatLiteral(value, indent + 4, indent + 4 + charLen(prefix), lineWidth, newline);
      if (i + 1 < entries.length) output += ",";
      output += newline;
    }
    output += " ".repeat(indent) + close;
    return output;
  }
  function formatRuneSource(source, lineWidth = 100) {
    const width = Math.max(20, Math.round(Number.isFinite(lineWidth) ? lineWidth : 100));
    const nlIdx = source.indexOf("\n");
    const newline = nlIdx > 0 && source[nlIdx - 1] === "\r" ? "\r\n" : "\n";
    let output = "";
    let runBlock = false;
    const levels = [];
    let raw = false;
    let logic = false;
    const lines = splitRustLines(source);
    const cursor2 = { idx: 0 };
    while (cursor2.idx < lines.length) {
      let line = lines[cursor2.idx++];
      if (logic && line.length > 0 && /\s/.test(line[0]) && !raw) {
        line = collectLogicContinuation(line, lines, cursor2);
      }
      const startsWs = line.length > 0 && /\s/.test(line[0]);
      const controlExpression = logic && startsWs ? formatControlExpression(line, width, newline) : null;
      if (line.startsWith("@")) {
        const firstPart = line.slice(1).split("/")[0];
        logic = firstPart !== void 0 && firstPart.trim() === "Logic";
        raw = false;
        runBlock = false;
        output += "@" + line.slice(1).split("/").map((p) => p.trim()).join("/");
      } else if (raw) {
        output += line;
        if (line.length === 0) raw = false;
      } else if (line.trim().length === 0) {
        output += line;
      } else if (!startsWs) {
        const trimmed = line.trimEnd();
        runBlock = trimmed === "run:" || trimmed === "setup:" || trimmed === "teardown:";
        levels.length = 0;
        raw = trimmed.endsWith(">");
        if (!trimmed.startsWith("#")) {
          const eqIdx = assignmentIndex(trimmed);
          if (eqIdx >= 0) {
            const lhs = trimmed.slice(0, eqIdx).trim();
            output += lhs + " = ";
            let value = trimmed.slice(eqIdx + 1).trim();
            if (value.startsWith("{") || value.startsWith("[")) {
              while (true) {
                const parsed = parseJsonLiteral(value);
                if (parsed.ok || !parsed.eof) break;
                if (cursor2.idx >= lines.length || lines[cursor2.idx].startsWith("@")) break;
                value += newline + lines[cursor2.idx++].trimEnd();
              }
            }
            const prefixWidth = charLen(lhs) + 3;
            if (value.includes("\n") || prefixWidth + charLen(value) > width) {
              const parsed = parseJsonLiteral(value);
              if (parsed.ok && parsed.value && isWrappableLiteral(parsed.value)) {
                output += formatLiteral(parsed.value, 0, prefixWidth, width, newline);
              } else {
                output += value;
              }
            } else {
              output += value;
            }
          } else {
            output += trimmed;
          }
        } else {
          output += line;
        }
      } else if (controlExpression !== null) {
        output += controlExpression;
      } else if (logic && !line.trimStart().startsWith("#") && !line.trimStart().startsWith("call ") && !line.trimEnd().endsWith(":") && (line.includes("{") || (() => {
        const eq = assignmentIndex(line);
        return eq >= 0 && line.slice(eq + 1).trimStart().startsWith("[");
      })() || expressionDepth(line) > 0)) {
        const indent = line.length - line.trimStart().length;
        let expr = line.trim();
        while (expressionDepth(expr) > 0) {
          if (cursor2.idx >= lines.length || lines[cursor2.idx].startsWith("@")) break;
          expr += " " + lines[cursor2.idx++].trim();
        }
        output += " ".repeat(indent);
        output += formatExpression(expr, indent, indent, width, newline);
      } else if (runBlock) {
        const indent = leadingWhitespaceCount(line);
        while (levels.length > 0 && levels[levels.length - 1] > indent) {
          levels.pop();
        }
        if (levels.length === 0 || levels[levels.length - 1] !== indent) {
          levels.push(indent);
        }
        output += "    ".repeat(levels.length) + line.trimStart();
      } else {
        output += line;
      }
      output += newline;
    }
    return output;
  }

  // src/rune_parse.ts
  function unquote(val) {
    const t = val.trim();
    if (t.length >= 2 && (t[0] === '"' && t[t.length - 1] === '"' || t[0] === "'" && t[t.length - 1] === "'")) {
      return t.slice(1, -1);
    }
    return t;
  }
  function parseScalarValue(raw) {
    const t = raw.trim();
    if (t === "") return "";
    if (t === "true") return true;
    if (t === "false") return false;
    if (t === "null") return null;
    if (/^-?(?:0|[1-9]\d*)(?:\.\d+)?$/.test(t)) return Number(t);
    if (t.startsWith("{") && t.endsWith("}") || t.startsWith("[") && t.endsWith("]")) {
      try {
        return JSON.parse(t);
      } catch {
        return t;
      }
    }
    return unquote(t);
  }
  function findUnquotedEq(line) {
    let quote = null;
    let escaped = false;
    for (let i = 0; i < line.length; i++) {
      const ch = line[i];
      if (escaped) {
        escaped = false;
        continue;
      }
      if (quote && ch === "\\") {
        escaped = true;
        continue;
      }
      if (ch === '"' || ch === "'") {
        quote = quote === ch ? null : quote ?? ch;
        continue;
      }
      if (!quote && ch === "=") {
        const prev = i > 0 ? line[i - 1] : "";
        const next2 = i + 1 < line.length ? line[i + 1] : "";
        if (prev !== "=" && prev !== "!" && prev !== "<" && prev !== ">" && next2 !== "=") {
          return i;
        }
      }
    }
    return -1;
  }
  function leadingIndent(line) {
    let n = 0;
    for (const ch of line) {
      if (ch === " " || ch === "	") n++;
      else break;
    }
    return n;
  }
  function resolveSeriesList(series, path) {
    if (path.length === 0) return null;
    let list = series[path[0]];
    if (!list) return null;
    for (let i = 1; i < path.length; i++) {
      const key2 = path[i];
      let found;
      for (let j = list.length - 1; j >= 0; j--) {
        const item = list[j];
        if (item && typeof item === "object" && !Array.isArray(item) && Object.prototype.hasOwnProperty.call(item, key2)) {
          const sub = item[key2];
          if (Array.isArray(sub)) {
            found = sub;
            break;
          }
        }
      }
      if (!found) return null;
      list = found;
    }
    return list;
  }
  function parseRuneSource(source) {
    const sections = [];
    const rawLines = String(source ?? "").replace(/\r\n/g, "\n").split("\n");
    let current = null;
    let seriesStack = [];
    let multilineKey = null;
    let multilineBuf = [];
    for (let i = 0; i < rawLines.length; i++) {
      const raw = rawLines[i];
      const trimmed = raw.trim();
      if (multilineKey !== null) {
        if (trimmed === "") {
          if (current) current.kv[multilineKey] = multilineBuf.join("\n");
          multilineKey = null;
          multilineBuf = [];
        } else {
          multilineBuf.push(raw.trimStart());
        }
        continue;
      }
      if (trimmed === "" || trimmed.startsWith("#")) {
        continue;
      }
      if (trimmed.startsWith("@")) {
        const path = trimmed.slice(1).split("/").map((s) => s.trim()).filter(Boolean);
        current = {
          kind: path[0] || "",
          name: path.length > 1 ? path.slice(1).join("/") : "",
          path,
          kv: {},
          series: {}
        };
        sections.push(current);
        seriesStack = [];
        continue;
      }
      if (!current) continue;
      const indent = leadingIndent(raw);
      const isIndented = indent > 0;
      const isInSeries = seriesStack.some((s) => indent > s.indent);
      if (!isInSeries && trimmed.endsWith(">") && !trimmed.includes("=") && !trimmed.startsWith("if ")) {
        multilineKey = trimmed.slice(0, -1).trim();
        multilineBuf = [];
        seriesStack = [];
        continue;
      }
      if (trimmed.endsWith(":")) {
        const key2 = trimmed.slice(0, -1).trim();
        while (seriesStack.length > 0 && indent <= seriesStack[seriesStack.length - 1].indent) {
          seriesStack.pop();
        }
        if (seriesStack.length === 0) {
          if (!current.series[key2]) current.series[key2] = [];
          seriesStack.push({ indent, path: [key2] });
        } else {
          const parentPath = seriesStack[seriesStack.length - 1].path;
          const parentList = resolveSeriesList(current.series, parentPath);
          if (parentList) {
            const nested = { [key2]: [] };
            parentList.push(nested);
            seriesStack.push({ indent, path: [...parentPath, key2] });
          } else {
            if (!current.series[key2]) current.series[key2] = [];
            seriesStack.push({ indent, path: [key2] });
          }
        }
        continue;
      }
      if (isIndented && seriesStack.length > 0) {
        while (seriesStack.length > 0 && indent <= seriesStack[seriesStack.length - 1].indent) {
          seriesStack.pop();
        }
        if (seriesStack.length > 0) {
          const list = resolveSeriesList(current.series, seriesStack[seriesStack.length - 1].path);
          if (list) {
            let itemText = trimmed;
            while (expressionDepth(itemText) > 0 && i + 1 < rawLines.length && !rawLines[i + 1].trim().startsWith("@")) {
              i++;
              itemText += "\n" + rawLines[i].trimEnd();
            }
            if (itemText.startsWith("- ") && !itemText.startsWith("--")) {
              itemText = itemText.slice(2).trim();
            }
            if (itemText.startsWith("{") && itemText.endsWith("}")) {
              try {
                list.push(JSON.parse(itemText));
                continue;
              } catch {
              }
            }
            list.push(itemText);
            continue;
          }
        }
      } else {
        seriesStack = [];
      }
      const eqIdx = findUnquotedEq(trimmed);
      if (eqIdx > 0) {
        const key2 = trimmed.slice(0, eqIdx).trim();
        let val = trimmed.slice(eqIdx + 1).trim();
        if ((val.startsWith("{") || val.startsWith("[")) && expressionDepth(val) > 0) {
          while (expressionDepth(val) > 0 && i + 1 < rawLines.length && !rawLines[i + 1].trim().startsWith("@")) {
            i++;
            val += "\n" + rawLines[i].trimEnd();
          }
        }
        current.kv[key2] = parseScalarValue(val);
      }
    }
    if (multilineKey !== null && current) {
      current.kv[multilineKey] = multilineBuf.join("\n");
    }
    return { sections };
  }

  // src/guppie_collection.ts
  var GuppieCollectionError = class extends Error {
  };
  function guppieRawObject(value) {
    const record = value;
    const raw = record.__isProxy ? record.__raw : void 0;
    return raw !== null && typeof raw === "object" ? raw : value;
  }
  function trackGuppieModelArray(name2, value) {
    const context = currentContext();
    const fields2 = context?.guppieAction && context.guppieModelReferenceArrays?.[context.guppieAction]?.[name2];
    if (!fields2 || !Array.isArray(value)) return;
    const raw = guppieRawObject(value);
    const existing = context?.guppieModelArrayFields?.get(raw);
    context?.guppieModelArrayFields?.set(raw, /* @__PURE__ */ new Set([...existing || [], ...fields2]));
    for (const item of value) trackGuppieModelItem(value, item);
  }
  function trackGuppieModelItem(array, item) {
    const context = currentContext();
    const fields2 = context?.guppieModelArrayFields?.get(guppieRawObject(array));
    if (!fields2 || item === null || typeof item !== "object" || Array.isArray(item)) return;
    const raw = guppieRawObject(item);
    const existing = context?.guppieModelReferences?.get(raw);
    context?.guppieModelReferences?.set(raw, /* @__PURE__ */ new Set([...existing || [], ...fields2]));
  }
  function checkGuppieModelReference(target, key2) {
    if (typeof key2 !== "string" || target === null || typeof target !== "object" || !currentContext()?.guppieModelReferences?.get(guppieRawObject(target))?.has(key2)) return;
    const record = target;
    if (record[key2] == null) {
      throw new GuppieCollectionError(`missing nested model reference ${key2}`);
    }
  }

  // src/core_expression.ts
  var precedence = {
    "??": 1,
    or: 2,
    "||": 2,
    and: 3,
    "&&": 3,
    "==": 4,
    "!=": 4,
    "===": 4,
    "!==": 4,
    contains: 4,
    "<": 5,
    ">": 5,
    "<=": 5,
    ">=": 5,
    "+": 6,
    "-": 6,
    "*": 7,
    "/": 7,
    "%": 7
  };
  var coreFunctions = {
    abs: Math.abs,
    floor: Math.floor,
    ceil: Math.ceil,
    round: Math.round,
    min: Math.min,
    max: Math.max,
    sqrt: Math.sqrt,
    pow: Math.pow,
    ln: Math.log,
    sin: (x) => Math.sin(x * Math.PI / 180),
    cos: (x) => Math.cos(x * Math.PI / 180),
    atan2: (y, x) => Math.atan2(y, x) * 180 / Math.PI,
    clamp: (x, lo, hi) => Math.max(lo, Math.min(hi, x)),
    range: (start, end, step = 1) => {
      if (end === void 0) {
        end = start;
        start = 0;
      }
      if (!Number.isFinite(start) || !Number.isFinite(end) || !Number.isFinite(step) || step === 0)
        throw new Error("range requires finite bounds and a nonzero step");
      const n = Math.max(0, Math.ceil((end - start) / step));
      if (n > 1e6) throw new Error("range exceeds 1000000 items");
      return Array.from({ length: n }, (_, i) => start + i * step);
    },
    len: (x) => x.length,
    keys: Object.keys,
    values: Object.values,
    repeat: (value, n) => {
      if (!Number.isInteger(n) || n < 0 || n > 1e6) throw new Error("invalid repeat count");
      return Array.from({ length: n }, () => value);
    },
    hex: (n, width = 0) => Math.trunc(n).toString(16).padStart(width, "0"),
    now: () => Date.now(),
    to_number: (v, fallback = 0) => {
      const n = Number(v);
      return Number.isFinite(n) ? n : fallback;
    },
    round_to: (v, digits = 0) => {
      const f = 10 ** Number(digits || 0);
      const r = Math.round(Number(v) * f) / f;
      return Object.is(r, -0) ? 0 : r;
    },
    deep_clone: (v) => cloneData(v),
    entries: (obj) => obj && typeof obj === "object" && !Array.isArray(obj) ? Object.entries(obj).map(([key2, value]) => ({ key: key2, value })) : [],
    insert_at: (arr, idx, val) => {
      if (!Array.isArray(arr)) return [];
      const copy = arr.slice();
      const pos = Math.max(0, Math.min(copy.length, Math.trunc(Number(idx) || 0)));
      copy.splice(pos, 0, val);
      return copy;
    },
    remove_at: (arr, idx) => {
      if (!Array.isArray(arr)) return [];
      const copy = arr.slice();
      const pos = Math.trunc(Number(idx));
      if (pos >= 0 && pos < copy.length) copy.splice(pos, 1);
      return copy;
    },
    replace_all: (s, from, to) => String(s ?? "").split(String(from)).join(String(to)),
    regex_replace: (s, pattern, replacement) => String(s ?? "").replace(new RegExp(String(pattern), "g"), String(replacement)),
    regex_match: (s, pattern) => {
      const match = String(s ?? "").match(new RegExp(String(pattern)));
      return match ? Array.from(match) : null;
    },
    "json.stringify": JSON.stringify,
    "json.parse": JSON.parse,
    "json.try_parse": (s) => {
      try {
        return JSON.parse(String(s));
      } catch {
        return null;
      }
    },
    "rune.format": (s, width) => formatRuneSource(String(s ?? ""), width === void 0 ? 100 : Number(width)),
    "rune.parse": (s) => parseRuneSource(String(s ?? ""))
  };
  var forbidden = /* @__PURE__ */ new Set(["__proto__", "constructor", "prototype"]);
  function safeKey(key2) {
    key2 = String(key2);
    if (forbidden.has(key2)) throw new Error(`Invalid member: ${key2}`);
    return key2;
  }
  function tokenize(source) {
    const out = [];
    let i = 0;
    while (i < source.length) {
      if (/\s/.test(source[i])) {
        i++;
        continue;
      }
      const tail = source.slice(i);
      const number = tail.match(/^(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?/);
      if (number) {
        out.push({ kind: "number", value: number[0] });
        i += number[0].length;
        continue;
      }
      if (source[i] === '"' || source[i] === "'") {
        const quote = source[i++];
        let value = "";
        let closed = false;
        while (i < source.length) {
          const c = source[i++];
          if (c === quote) {
            closed = true;
            break;
          }
          if (c === "\\") {
            const e = source[i++];
            const escapes = { n: "\n", r: "\r", t: "	", b: "\b", f: "\f", "/": "/", "\\": "\\", '"': '"', "'": "'" };
            if (e === "u") {
              const hex = source.slice(i, i + 4);
              if (!/^[\da-fA-F]{4}$/.test(hex)) throw new Error("Invalid Unicode escape");
              value += String.fromCharCode(parseInt(hex, 16));
              i += 4;
              continue;
            }
            if (!(e in escapes)) throw new Error("Invalid string escape");
            value += escapes[e];
          } else value += c;
        }
        if (!closed) throw new Error("Unclosed string");
        out.push({ kind: "string", value });
        continue;
      }
      const id = tail.match(/^[A-Za-z_$][\w$]*/);
      if (id) {
        out.push({ kind: "id", value: id[0] });
        i += id[0].length;
        continue;
      }
      const op = tail.match(/^(?:\.\.\.|\?\?|&&|\|\||===|!==|==|!=|<=|>=|=>|[+*/%<>()\[\]{},.:?!-])/);
      if (!op) throw new Error(`Unexpected token: ${tail.slice(0, 20)}`);
      out.push({ kind: "op", value: op[0] });
      i += op[0].length;
    }
    out.push({ kind: "eof", value: "" });
    return out;
  }
  function parseCoreExpression(source) {
    const tokens2 = tokenize(source);
    let pos = 0, depth = 0;
    const peek = () => tokens2[pos].value;
    const take = () => tokens2[pos++];
    const expect = (s) => {
      if (take().value !== s) throw new Error(`Expected ${s}`);
    };
    function expression(min = 0) {
      if (++depth > 128) throw new Error("Expression nesting exceeds 128");
      const t = take();
      let left;
      if (t.kind === "number") left = { kind: "literal", value: Number(t.value) };
      else if (t.kind === "string") left = { kind: "literal", value: t.value };
      else if (["true", "false", "null"].includes(t.value)) left = { kind: "literal", value: JSON.parse(t.value) };
      else if (["-", "+", "!", "not"].includes(t.value)) left = { kind: "unary", value: t.value, items: [expression(8)] };
      else if (t.value === "(") {
        left = expression();
        expect(")");
      } else if (t.value === "grid" && !["", ".", "["].includes(peek())) {
        const cols = expression(8);
        expect("x");
        const rows2 = expression(8);
        if (!["at", "from"].includes(take().value)) throw new Error("Expected at or from");
        expect("(");
        const x = expression();
        expect(",");
        const y = expression();
        expect(")");
        expect("step");
        expect("(");
        const dx = expression();
        expect(",");
        const dy = expression();
        expect(")");
        let overrides = { kind: "object", items: [] };
        if (peek() === "with") {
          take();
          overrides = expression(8);
        }
        left = { kind: "grid", items: [cols, rows2, x, y, dx, dy, overrides] };
      } else if (t.value === "[") {
        const items = [];
        while (peek() !== "]") {
          if (peek() === "...") {
            take();
            items.push({ kind: "spread", items: [expression()] });
          } else items.push(expression());
          if (peek() !== ",") break;
          take();
        }
        expect("]");
        left = { kind: "array", items };
      } else if (t.value === "{") {
        const items = [];
        while (peek() !== "}") {
          if (peek() === "...") {
            take();
            items.push(["...", expression()]);
            if (peek() !== ",") break;
            take();
            continue;
          }
          const key2 = take();
          if (!["id", "string"].includes(key2.kind)) throw new Error("Invalid object key");
          let value;
          if (peek() === ":") {
            take();
            value = expression();
          } else if (key2.kind === "id" && [",", "}"].includes(peek())) value = { kind: "id", value: key2.value };
          else throw new Error("Expected : after object key");
          items.push([safeKey(key2.value), value]);
          if (peek() !== ",") break;
          take();
        }
        expect("}");
        left = { kind: "object", items };
      } else if (t.kind === "id") {
        if (peek() === "=>") {
          take();
          left = { kind: "lambda", value: t.value, items: [expression()] };
        } else left = { kind: "id", value: t.value };
      } else throw new Error(`Expected expression, got ${t.value || "end of input"}`);
      while (true) {
        if (peek() === ".") {
          take();
          const key2 = take();
          if (key2.kind !== "id") throw new Error("Expected member name");
          left = { kind: "member", items: [left, { kind: "literal", value: safeKey(key2.value) }] };
          continue;
        }
        if (peek() === "[") {
          take();
          if (peek() === "]") {
            take();
            const key2 = take();
            if (key2.kind !== "id") throw new Error("Expected lookup property after []");
            left = { kind: "lookup", value: safeKey(key2.value), items: [left] };
          } else {
            const key2 = expression();
            expect("]");
            left = { kind: "member", items: [left, key2], computed: true };
          }
          continue;
        }
        if (peek() === "(") {
          take();
          const args = [];
          while (peek() !== ")") {
            args.push(expression());
            if (peek() !== ",") break;
            take();
          }
          expect(")");
          left = { kind: "call", items: [left, ...args] };
          continue;
        }
        if (min <= 0 && ["with", "all"].includes(peek())) {
          take();
          left = { kind: "overlay", items: [left, expression(8)] };
          continue;
        }
        if (peek() === "*" && min <= 7 && left.kind === "object") {
          take();
          const count = expression(8);
          const props = [];
          let step = { kind: "literal", value: 0 };
          if (peek() === "inc") {
            take();
            const parens = peek() === "(";
            if (parens) take();
            do {
              const key2 = take();
              if (!["id", "string"].includes(key2.kind)) throw new Error("Expected increment property");
              props.push(safeKey(key2.value));
              if (peek() !== ",") break;
              take();
            } while (true);
            if (parens) expect(")");
            expect("by");
            step = expression(8);
          }
          let overrides = { kind: "object", items: [] };
          if (peek() === "with") {
            take();
            overrides = expression(8);
          }
          left = { kind: "generate", props, items: [left, count, step, overrides] };
          continue;
        }
        const op = peek(), rank = precedence[op];
        if (rank === void 0 || rank < min) break;
        take();
        left = { kind: "binary", value: op, items: [left, expression(rank + 1)] };
      }
      if (min === 0 && peek() === "?") {
        take();
        const yes = expression();
        expect(":");
        left = { kind: "ternary", items: [left, yes, expression()] };
      }
      depth--;
      return left;
    }
    const ast = expression();
    if (tokens2[pos].kind !== "eof") throw new Error(`Unexpected token: ${peek()}`);
    return ast;
  }
  function callName(e) {
    if (e.kind === "id") return e.value;
    if (e.kind === "member" && e.items[1].kind === "literal") {
      const parent2 = callName(e.items[0]);
      if (parent2) return parent2 + "." + e.items[1].value;
    }
    return void 0;
  }
  function evaluateCoreExpression(e, scope, functions = coreFunctions, checkLiteralIndex, receiver = false) {
    const ev = (n) => evaluateCoreExpression(n, scope, functions, checkLiteralIndex);
    switch (e.kind) {
      case "literal":
        return e.value;
      case "id":
        return scope[e.value];
      case "array":
        return e.items.flatMap((item) => {
          if (item.kind === "spread") {
            const value2 = ev(item.items[0]);
            return Array.isArray(value2) ? value2 : [];
          }
          const value = ev(item);
          return expandsCollection(item) && Array.isArray(value) ? value : [value];
        });
      case "object": {
        const obj = {};
        for (const [k, v] of e.items) {
          if (k === "...") {
            const src = ev(v);
            if (src && typeof src === "object" && !Array.isArray(src)) {
              for (const [sk, sv] of Object.entries(src)) obj[safeKey(sk)] = sv;
            }
          } else {
            obj[k] = ev(v);
          }
        }
        return obj;
      }
      case "member": {
        const target = evaluateCoreExpression(e.items[0], scope, functions, checkLiteralIndex, true);
        if (target == null) return void 0;
        const key2 = ev(e.items[1]);
        if (e.computed && Array.isArray(target)) checkLiteralIndex?.(key2, target, e.items[0].kind === "array");
        if (receiver) checkGuppieModelReference(target, key2);
        return target[safeKey(key2)];
      }
      case "lookup": {
        const source = ev(e.items[0]);
        if (scope[e.value] === void 0) return void 0;
        return Array.isArray(source) ? source.find((item) => String(item?.[e.value]) === String(scope[e.value])) : void 0;
      }
      case "overlay": {
        const [source, overrides] = e.items;
        const value = source.kind === "id" && !Object.prototype.hasOwnProperty.call(scope, source.value) ? scope[`${source.value}_batch`] : ev(source);
        return overlay(value, ev(overrides));
      }
      case "generate": {
        const count = collectionCount(ev(e.items[1]));
        const step = finiteNumber(ev(e.items[2]));
        return Array.from({ length: count }, (_, i) => {
          const local2 = { ...scope, i };
          const item = cloneData(evaluateCoreExpression(e.items[0], local2, functions, checkLiteralIndex));
          for (const prop of e.props) if (typeof item[prop] === "number") item[prop] += i * step;
          return overlay(item, evaluateCoreExpression(e.items[3], local2, functions, checkLiteralIndex));
        });
      }
      case "grid": {
        const [cols, rows2] = e.items.slice(0, 2).map((item) => collectionCount(ev(item)));
        const count = collectionCount(cols * rows2);
        const [x, y, dx, dy] = e.items.slice(2, 6).map((item) => finiteNumber(ev(item)));
        return Array.from({ length: count }, (_, i) => {
          const col = i % cols, row = Math.floor(i / cols);
          const item = { x: x + col * dx, y: y + row * dy, start_x: x + col * dx, start_y: y + row * dy, col, row };
          return overlay(item, evaluateCoreExpression(e.items[6], { ...scope, i, col, row, c: col, r: row }, functions, checkLiteralIndex));
        });
      }
      case "unary": {
        const v = ev(e.items[0]);
        return e.value === "-" ? -v : e.value === "+" ? +v : !v;
      }
      case "ternary":
        return ev(e.items[0]) ? ev(e.items[1]) : ev(e.items[2]);
      case "lambda":
        return (value) => evaluateCoreExpression(e.items[0], { ...scope, [e.value]: value }, functions, checkLiteralIndex);
      case "call": {
        const a = e.items[0];
        const name2 = callName(a);
        const args = e.items.slice(1).map(ev);
        if (name2 && Object.prototype.hasOwnProperty.call(functions, name2)) return functions[name2](...args);
        if (a.kind === "member") {
          const receiver2 = ev(a.items[0]), key2 = safeKey(ev(a.items[1]));
          const arrays = ["push", "pop", "join", "slice", "concat", "map", "filter", "find", "findIndex", "some", "every", "includes", "indexOf"];
          const strings = ["join", "slice", "includes", "indexOf", "split", "trim", "startsWith", "endsWith", "replace", "toLowerCase", "toUpperCase", "padStart"];
          if (Array.isArray(receiver2) && arrays.includes(key2) || typeof receiver2 === "string" && strings.includes(key2)) {
            const result = receiver2[key2](...args);
            if (key2 === "push" || key2 === "pop") entitiesChanged(receiver2);
            return result;
          }
        }
        throw new Error(`Unknown function: ${name2 || "expression"}`);
      }
      case "binary": {
        const [a, b] = e.items;
        const x = ev(a);
        if (e.value === "??") return x === null || x === void 0 || x === "" ? ev(b) : x;
        if (["and", "&&"].includes(e.value)) return Boolean(x) && Boolean(ev(b));
        if (["or", "||"].includes(e.value)) return Boolean(x) || Boolean(ev(b));
        const y = ev(b);
        switch (e.value) {
          case "+":
            return x + y;
          case "-":
            return x - y;
          case "*":
            return x * y;
          case "/":
            return x / y;
          case "%":
            return x % y;
          case "==":
            return x == null && y == null || String(x) === String(y);
          case "!=":
            return !(x == null && y == null) && String(x) !== String(y);
          case "===":
            return strictEqual(x, y);
          case "!==":
            return !strictEqual(x, y);
          case "<":
            return x < y;
          case ">":
            return x > y;
          case "<=":
            return x <= y;
          case ">=":
            return x >= y;
          case "contains":
            return String(x).toLowerCase().includes(String(y).toLowerCase());
        }
      }
    }
    throw new Error("Unknown expression");
  }
  function expandsCollection(e) {
    return e.kind === "generate" || e.kind === "grid" || e.kind === "overlay";
  }
  function collectionCount(value) {
    if (!Number.isInteger(value) || value < 0 || value > 1e6) throw new Error("Invalid generator count (0..1000000)");
    return value;
  }
  function finiteNumber(value) {
    if (typeof value !== "number" || !Number.isFinite(value)) throw new Error("Generator coordinates and steps must be finite numbers");
    return value;
  }
  function cloneData(value) {
    if (Array.isArray(value)) return value.map(cloneData);
    if (value && typeof value === "object") return Object.fromEntries(Object.entries(value).map(([k, v]) => [safeKey(k), cloneData(v)]));
    return value;
  }
  function overlay(source, overrides) {
    if (!overrides || typeof overrides !== "object" || Array.isArray(overrides)) throw new Error("with/all requires an object");
    const copy = (item) => item && typeof item === "object" && !Array.isArray(item) ? { ...cloneData(item), ...cloneData(overrides) } : item;
    if (Array.isArray(source)) return source.map(copy);
    if (!source || typeof source !== "object") throw new Error("with/all requires an object or array");
    return copy(source);
  }
  function assignCoreTarget(target, value, scope, functions = coreFunctions) {
    if (target.kind === "id") {
      scope[safeKey(target.value)] = value;
      return;
    }
    if (target.kind === "lookup") {
      const source = evaluateCoreExpression(target.items[0], scope, functions);
      if (!Array.isArray(source)) throw new Error("Lookup requires an array");
      if (scope[target.value] === void 0) return;
      const index2 = source.findIndex((item) => String(item?.[target.value]) === String(scope[target.value]));
      if (index2 >= 0) {
        source[index2] = value;
        entitiesChanged(source);
      }
      return;
    }
    if (target.kind !== "member") throw new Error("Invalid assignment target");
    const parent2 = evaluateCoreExpression(target.items[0], scope, functions);
    if (parent2 == null && containsLookup(target)) return;
    if (parent2 == null) throw new Error("Missing assignment receiver");
    parent2[safeKey(evaluateCoreExpression(target.items[1], scope, functions))] = value;
  }
  function containsLookup(e) {
    return e.kind === "lookup" || e.kind === "member" && containsLookup(e.items[0]);
  }
  function compileCoreExpression(source, resolveFunction, checkLiteralIndex) {
    try {
      let supported2 = function(e) {
        if (e.kind === "call" && !Object.prototype.hasOwnProperty.call(coreFunctions, callName(e.items[0]) || "")) {
          const callee = e.items[0];
          const name2 = callName(callee);
          const extension = name2 ? resolveFunction?.(name2) : void 0;
          if (name2 && extension) {
            extensions.set(name2, extension);
            return e.items.slice(1).every(supported2);
          }
          if (callee.kind !== "member" || callee.items[1].kind !== "literal") return false;
          const method = String(callee.items[1].value);
          if (!["push", "pop", "join", "slice", "concat", "map", "filter", "find", "findIndex", "some", "every", "includes", "indexOf", "split", "trim", "startsWith", "endsWith", "replace", "toLowerCase", "toUpperCase", "padStart"].includes(method)) return false;
          if (["map", "filter", "find", "findIndex", "some", "every"].includes(method) && e.items[1]?.kind !== "lambda") return false;
        }
        if (e.kind === "object") return e.items.every(([, value]) => supported2(value));
        return !("items" in e) || e.items.every(supported2);
      };
      var supported = supported2;
      const ast = parseCoreExpression(source);
      const extensions = /* @__PURE__ */ new Map();
      if (!supported2(ast)) return null;
      if (!extensions.size) return (scope) => evaluateCoreExpression(ast, scope, coreFunctions, checkLiteralIndex);
      return (scope) => {
        const functions = { ...coreFunctions };
        for (const [name2, invoke] of extensions) functions[name2] = (...args) => invoke(scope, args);
        return evaluateCoreExpression(ast, scope, functions, checkLiteralIndex);
      };
    } catch {
      return null;
    }
  }

  // ../rune-emulator/src/parser/lexer.ts
  var SECTION_RE = /^@([A-Za-z][A-Za-z0-9_/-]*)(.*)$/;
  var SHEBANG_RE = /^#!RUNE\s*$/;
  var COMMENT_RE = /^#/;
  var IMPORT_RE = /^import\s+"(.+)"\s*$/;
  var KV_RE = /^([A-Za-z_][\w.-]*)\s*=\s*(.*)$/;
  var BLOCK_HEADER_RE = /^([A-Za-z_][\w-]*):\s*(?:#.*)?$/;
  function countLeadingSpaces(line) {
    let i = 0;
    while (i < line.length && line[i] === " ") i++;
    return i;
  }
  function tokenize2(source) {
    const lines = source.split(/\r?\n/);
    const tokens2 = [];
    for (let i = 0; i < lines.length; i++) {
      const rawLine = lines[i];
      const lineNum = i + 1;
      const indent = countLeadingSpaces(rawLine);
      const trimmed = rawLine.slice(indent);
      if (trimmed === "") {
        tokens2.push({ kind: "Blank", raw: rawLine, indent, line: lineNum });
        continue;
      }
      if (COMMENT_RE.test(trimmed) && !SHEBANG_RE.test(trimmed)) {
        tokens2.push({ kind: "Comment", raw: trimmed, indent, line: lineNum });
        continue;
      }
      if (indent === 0) {
        if (SHEBANG_RE.test(trimmed)) {
          tokens2.push({ kind: "Shebang", raw: trimmed, indent: 0, line: lineNum });
          continue;
        }
        const importMatch = trimmed.match(IMPORT_RE);
        if (importMatch) {
          tokens2.push({ kind: "Import", raw: importMatch[1], indent: 0, line: lineNum });
          continue;
        }
        const sectionMatch = trimmed.match(SECTION_RE);
        if (sectionMatch) {
          tokens2.push({ kind: "Section", raw: trimmed, indent: 0, line: lineNum });
          continue;
        }
        if (BLOCK_HEADER_RE.test(trimmed)) {
          tokens2.push({ kind: "BlockHeader", raw: trimmed, indent: 0, line: lineNum });
          continue;
        }
        if (KV_RE.test(trimmed)) {
          tokens2.push({ kind: "KeyValue", raw: trimmed, indent: 0, line: lineNum });
          continue;
        }
        tokens2.push({ kind: "BlockLine", raw: trimmed, indent: 0, line: lineNum });
        continue;
      }
      if (BLOCK_HEADER_RE.test(trimmed)) {
        tokens2.push({ kind: "BlockHeader", raw: trimmed, indent, line: lineNum });
        continue;
      }
      tokens2.push({ kind: "BlockLine", raw: trimmed, indent, line: lineNum });
    }
    return tokens2;
  }

  // ../rune-emulator/src/parser/section-parser.ts
  var BUILTIN_NAMES = /* @__PURE__ */ new Set([
    "log",
    "respond",
    "return",
    "parse-json",
    "validate",
    "csv.read",
    "csv.write",
    "csv.append",
    "json.read",
    "json.write",
    "memory.set",
    "memory.get",
    "memory.clear",
    "memory.del",
    "set-memory",
    "get-memory",
    "clear-memory",
    "del-memory",
    "append",
    "memory.append",
    "load-rune",
    "is-set",
    "delete",
    "ws.id",
    "ws.send",
    "ws.broadcast",
    "broadcast-websocket",
    "stop",
    "to-number",
    "to-string",
    "to-bool",
    "to-json",
    "uuid.v4",
    "uuid",
    "now",
    "summarize",
    "str.lower",
    "str.trim",
    "str.contains",
    "str.split",
    "str.join",
    "list.sort-by",
    "list.slice",
    "list.map"
  ]);
  function parseRunSteps(lines, baseIndent) {
    const steps = [];
    let i = 0;
    while (i < lines.length) {
      const { text, indent } = lines[i];
      if (indent < baseIndent) break;
      if (indent > baseIndent) {
        i++;
        continue;
      }
      i++;
      if (text.startsWith("if ") && text.endsWith(":")) {
        const condition = text.slice(3, -1).trim();
        const bodyLines = [];
        while (i < lines.length && lines[i].indent > baseIndent) {
          bodyLines.push(lines[i]);
          i++;
        }
        const bodyIndent = bodyLines.length > 0 ? bodyLines[0].indent : baseIndent + 4;
        const body = parseRunSteps(bodyLines, bodyIndent);
        const step = { kind: "if", condition, body };
        steps.push(step);
        continue;
      }
      const forMatch = text.match(/^for\s+([A-Za-z_][\w]*)\s+in\s+(.+):$/);
      if (forMatch) {
        const variable = forMatch[1];
        const iterable = forMatch[2].trim();
        const bodyLines = [];
        while (i < lines.length && lines[i].indent > baseIndent) {
          bodyLines.push(lines[i]);
          i++;
        }
        const bodyIndent = bodyLines.length > 0 ? bodyLines[0].indent : baseIndent + 4;
        const body = parseRunSteps(bodyLines, bodyIndent);
        const step = { kind: "for", variable, iterable, body };
        steps.push(step);
        continue;
      }
      const assignMatch = text.match(/^(.+?)(?<![!<>=])=(?!=)(.*)$/);
      if (assignMatch && !text.match(/^.+?\.push\(/)) {
        const rawLhs = assignMatch[1].trim().replace(/^(?:local|let)\s+/, "");
        const compound = rawLhs.match(/^(.+?)\s*([+*/-])$/);
        const lhs = compound ? compound[1].trim() : rawLhs;
        let rhs = assignMatch[2].trim();
        if (compound) rhs = `(${lhs}) ${compound[2]} (${rhs})`;
        if (/^[A-Za-z_][\w.\-[\]()]*$/.test(lhs) && !lhs.includes(" ")) {
          const countBraces = (s) => (s.match(/\{/g) || []).length - (s.match(/\}/g) || []).length;
          const countBrackets = (s) => (s.match(/\[/g) || []).length - (s.match(/\]/g) || []).length;
          let braceBalance = countBraces(rhs);
          let bracketBalance = countBrackets(rhs);
          while (i < lines.length && (braceBalance > 0 || bracketBalance > 0)) {
            const nextText = lines[i].text.trim();
            rhs += " " + nextText;
            braceBalance += countBraces(nextText);
            bracketBalance += countBrackets(nextText);
            i++;
          }
          const rhsFirst = rhs.split(/\s+/)[0];
          if (BUILTIN_NAMES.has(rhsFirst)) {
            const builtinArgs = rhs.slice(rhsFirst.length).trim();
            const step = {
              kind: "assignment",
              lhs,
              rhs: builtinArgs ? `${rhsFirst} ${builtinArgs}` : rhsFirst
            };
            steps.push(step);
          } else {
            const step = { kind: "assignment", lhs, rhs };
            steps.push(step);
          }
          continue;
        }
      }
      const pushMatch = text.match(/^(.+?)\.push\((.+)\)$/);
      if (pushMatch) {
        steps.push({ kind: "raw", text });
        continue;
      }
      const firstToken = text.split(/\s+/)[0];
      if (BUILTIN_NAMES.has(firstToken)) {
        let rest = text.slice(firstToken.length).trim();
        const countBraces = (s) => (s.match(/\{/g) || []).length - (s.match(/\}/g) || []).length;
        const countBrackets = (s) => (s.match(/\[/g) || []).length - (s.match(/\]/g) || []).length;
        let braceBalance = countBraces(rest);
        let bracketBalance = countBrackets(rest);
        while (i < lines.length && (braceBalance > 0 || bracketBalance > 0)) {
          const nextText = lines[i].text.trim();
          rest += " " + nextText;
          braceBalance += countBraces(nextText);
          bracketBalance += countBrackets(nextText);
          i++;
        }
        const args = parseBuiltinArgs(rest);
        const step = { kind: "builtin", name: firstToken, args };
        steps.push(step);
        continue;
      }
      steps.push({ kind: "raw", text });
    }
    return steps;
  }
  function parseBuiltinArgs(raw) {
    if (!raw) return [];
    const args = [];
    let current = "";
    let inString = false;
    let stringChar = "";
    let escaped = false;
    let depth = 0;
    for (let i = 0; i < raw.length; i++) {
      const ch = raw[i];
      if (inString) {
        if (escaped) {
          current += ch;
          escaped = false;
        } else if (ch === "\\") {
          current += ch;
          escaped = true;
        } else if (ch === stringChar) {
          current += ch;
          inString = false;
        } else {
          current += ch;
        }
      } else if (ch === '"' || ch === "'") {
        inString = true;
        stringChar = ch;
        current += ch;
      } else if (ch === "{" || ch === "[" || ch === "(") {
        depth++;
        current += ch;
      } else if (ch === "}" || ch === "]" || ch === ")") {
        if (depth > 0) depth--;
        current += ch;
      } else if ((ch === " " || ch === "	") && depth === 0) {
        if (current) {
          args.push(current);
          current = "";
        }
      } else {
        current += ch;
      }
    }
    if (current) args.push(current);
    return args;
  }
  function parseKeyValue(raw) {
    const eqIdx = raw.indexOf("=");
    if (eqIdx === -1) return [raw.trim(), ""];
    const key2 = raw.slice(0, eqIdx).trim();
    const valStr = raw.slice(eqIdx + 1).trim();
    if (valStr.startsWith("{") || valStr.startsWith("[")) {
      try {
        return [key2, JSON.parse(valStr)];
      } catch (_) {
      }
    }
    return [key2, valStr];
  }
  function parseSections(source) {
    const tokens2 = tokenize2(source);
    const doc = {
      shebang: false,
      imports: [],
      app: null,
      schemas: {},
      routes: [],
      authSchemes: {},
      rawSections: {},
      graphql: { types: {}, fields: [] }
    };
    const sectionBoundaries = [];
    for (let i = 0; i < tokens2.length; i++) {
      const tok = tokens2[i];
      if (tok.kind === "Shebang") {
        doc.shebang = true;
        continue;
      }
      if (tok.kind === "Import") {
        doc.imports.push(tok.raw);
        continue;
      }
      if (tok.kind === "Comment" || tok.kind === "Blank") {
        continue;
      }
      if (tok.kind === "Section") {
        if (sectionBoundaries.length > 0) {
          sectionBoundaries[sectionBoundaries.length - 1].endIdx = i;
        }
        sectionBoundaries.push({ sectionRaw: tok.raw, startIdx: i + 1, endIdx: tokens2.length });
      }
    }
    for (const boundary of sectionBoundaries) {
      const sectionLine = boundary.sectionRaw;
      const sectionTokens = tokens2.slice(boundary.startIdx, boundary.endIdx).filter((t) => t.kind !== "Blank" && t.kind !== "Comment");
      const sectionMatch = sectionLine.match(/^@([A-Za-z][A-Za-z0-9_-]*)(?:\/(.+))?$/);
      if (!sectionMatch) continue;
      const sectionType = sectionMatch[1];
      const sectionSub = sectionMatch[2]?.trim() ?? "";
      if (sectionType === "App") {
        doc.app = parseAppSection(sectionTokens);
      } else if (sectionType === "Schema") {
        const schemaName = sectionSub;
        doc.schemas[schemaName] = parseSchemaSection(sectionTokens);
      } else if (sectionType === "Type") {
        doc.graphql.types[sectionSub] = parseSchemaSection(sectionTokens);
      } else if (sectionType === "GraphQL") {
        const [operation, type] = sectionSub.split("/");
        if (operation !== "Query" && operation !== "Mutation") {
          throw new Error(`Unsupported GraphQL section: ${sectionSub}`);
        }
        let sectionRoles = [];
        let sectionScopes = [];
        let field2 = null;
        let body = [];
        const finish2 = () => {
          if (field2) {
            field2.run = parseRunSteps(body, body[0]?.indent ?? 4);
            if (sectionRoles.length) field2.roles = sectionRoles.slice();
            if (sectionScopes.length) field2.scopes = sectionScopes.slice();
            doc.graphql.fields.push(field2);
          }
        };
        for (const token of sectionTokens) {
          if (!field2 && token.indent === 0 && token.kind === "KeyValue") {
            const [k, v] = parseKeyValue(token.raw);
            const parseList = (rawVal) => {
              if (Array.isArray(rawVal)) return rawVal.map(String);
              const s = String(rawVal ?? "").trim();
              if (!s) return [];
              if (s.startsWith("[") && s.endsWith("]")) {
                try {
                  const p = JSON.parse(s);
                  if (Array.isArray(p)) return p.map(String);
                } catch {
                }
                return s.slice(1, -1).split(",").map((x) => x.trim().replace(/^["']|["']$/g, "")).filter(Boolean);
              }
              return s.split(",").map((x) => x.trim().replace(/^["']|["']$/g, "")).filter(Boolean);
            };
            if (k === "roles") sectionRoles = parseList(v);
            else if (k === "scopes") sectionScopes = parseList(v);
          } else if (token.indent === 0 && token.raw.endsWith(":")) {
            finish2();
            field2 = parseGraphqlField(token.raw.slice(0, -1), operation === "Query" ? "query" : "mutation", type);
            body = [];
          } else if (field2) {
            body.push({ text: token.raw, indent: token.indent });
          }
        }
        finish2();
      } else if (sectionType === "Query" || sectionType === "Mutation") {
        const field2 = parseGraphqlField(sectionSub, sectionType === "Query" ? "query" : "mutation");
        const body = sectionTokens.filter((token) => !(token.indent === 0 && token.raw === "run:"));
        field2.run = parseRunSteps(body.map((token) => ({ text: token.raw, indent: token.indent })), body[0]?.indent ?? 4);
        doc.graphql.fields.push(field2);
      } else if (sectionType === "Route") {
        const route = parseRouteSection(sectionSub, sectionTokens);
        if (route) doc.routes.push(route);
      } else if (sectionType === "Authentication") {
        const authName = sectionSub || "default";
        doc.authSchemes[authName] = parseAuthSection(authName, sectionTokens);
      } else {
        const kvData = {};
        let record = null;
        for (const tok of sectionTokens) {
          const startsRecord = tok.raw.startsWith("+ ");
          const raw = startsRecord ? tok.raw.slice(2).trim() : tok.raw;
          if (startsRecord) {
            record = {};
            kvData.record ?? (kvData.record = []);
            kvData.record.push(record);
          }
          if (raw.includes("=") && (record || tok.kind === "KeyValue")) {
            const [key3, value] = parseKeyValue(raw);
            let parsed = value;
            if (typeof value === "string") {
              try {
                parsed = JSON.parse(value);
              } catch (_) {
              }
            }
            (record ?? kvData)[key3] = parsed;
          }
        }
        const key2 = sectionSub ? `${sectionType}/${sectionSub}` : sectionType;
        doc.rawSections[key2] = kvData;
      }
    }
    return doc;
  }
  function parseGraphqlField(signature, kind, type) {
    const match = signature.match(/^([_A-Za-z]\w*)(?:\((.*?)\))?\s*(?:->\s*(.+))?$/);
    if (!match) throw new Error(`Invalid GraphQL resolver: ${signature}`);
    const [, name2, parameters, declaredType] = match;
    const args = {};
    for (const parameter of parameters?.split(",") ?? []) {
      if (!parameter.trim()) continue;
      const argument = parameter.trim().match(/^([_A-Za-z]\w*)\s*:\s*([\w[\]!]+)$/);
      if (!argument) throw new Error(`Invalid GraphQL argument: ${parameter}`);
      args[argument[1]] = argument[2];
    }
    const singular = name2.endsWith("s") ? name2.replace(/s+$/, "") : name2;
    const inferred = singular.charAt(0).toUpperCase() + singular.slice(1);
    const returnType = declaredType ?? (type ? `${type}!` : kind === "mutation" ? "JSON" : name2.endsWith("s") ? `[${inferred}!]!` : `${inferred}!`);
    return { kind, name: name2, args, returnType, run: [] };
  }
  function parseAppSection(tokens2) {
    const app = {
      name: "",
      type: "REST",
      run: []
    };
    let inRunBlock = false;
    let runBlockIndent = -1;
    const runLines = [];
    for (const tok of tokens2) {
      if (tok.kind === "BlockHeader" && tok.raw.replace(/:.*/, "") === "run") {
        inRunBlock = true;
        runBlockIndent = -1;
        continue;
      }
      if (inRunBlock && tok.kind === "BlockLine") {
        if (runBlockIndent === -1) runBlockIndent = tok.indent;
        runLines.push({ text: tok.raw, indent: tok.indent });
        continue;
      }
      if (tok.kind === "KeyValue" && !inRunBlock) {
        const [k, v] = parseKeyValue(tok.raw);
        if (k === "name") app.name = String(v);
        else if (k === "type") app.type = String(v);
        else if (k === "version") app.version = String(v);
        else {
          let parsed = v;
          if (typeof v === "string") {
            const t = v.trim();
            if (t === "true") parsed = true;
            else if (t === "false") parsed = false;
            else if (t.startsWith("{") && t.endsWith("}") || t.startsWith("[") && t.endsWith("]")) {
              try {
                parsed = JSON.parse(t);
              } catch {
              }
            }
          }
          app[k] = parsed;
        }
      }
    }
    if (runLines.length > 0) {
      app.run = parseRunSteps(runLines, runBlockIndent === -1 ? runLines[0]?.indent ?? 4 : runBlockIndent);
    }
    return app;
  }
  function parseSchemaSection(tokens2) {
    const schema = { fields: {} };
    let inFieldsBlock = false;
    for (const tok of tokens2) {
      if (tok.kind === "BlockHeader" && tok.raw.replace(/:.*/, "") === "fields") {
        inFieldsBlock = true;
        continue;
      }
      if (inFieldsBlock && tok.kind === "BlockLine") {
        const colonMatch = tok.raw.match(/^([A-Za-z_]\w*)\s*:\s*(.+)$/);
        if (colonMatch) {
          schema.fields[colonMatch[1]] = colonMatch[2].trim();
        }
        continue;
      }
      if (tok.kind === "KeyValue") {
        const eqIdx = tok.raw.indexOf("=");
        if (eqIdx !== -1) {
          const fieldName = tok.raw.slice(0, eqIdx).trim();
          const fieldType = tok.raw.slice(eqIdx + 1).trim();
          schema.fields[fieldName] = fieldType;
        }
      }
    }
    return schema;
  }
  function parseAuthSection(name2, tokens2) {
    const scheme = {
      name: name2,
      type: "jwt",
      kv: {},
      users: [],
      keys: [],
      tokens: []
    };
    let activeSeries = null;
    for (const tok of tokens2) {
      if (tok.kind === "BlockHeader") {
        const header3 = tok.raw.replace(/:.*/, "").trim().toLowerCase();
        if (header3 === "users" || header3 === "keys" || header3 === "tokens") {
          activeSeries = header3;
        } else {
          activeSeries = null;
        }
        continue;
      }
      if (activeSeries && tok.kind === "BlockLine") {
        const raw = tok.raw.trim();
        if (raw.startsWith("{")) {
          try {
            const parsed = JSON.parse(raw);
            if (parsed && typeof parsed === "object") {
              scheme[activeSeries].push(parsed);
            }
          } catch {
          }
        }
        continue;
      }
      if (tok.kind === "KeyValue") {
        activeSeries = null;
        const [k, v] = parseKeyValue(tok.raw);
        let parsed = v;
        if (typeof v === "string") {
          const t = v.trim();
          if (t === "true") parsed = true;
          else if (t === "false") parsed = false;
          else if (t.startsWith("{") && t.endsWith("}") || t.startsWith("[") && t.endsWith("]")) {
            try {
              parsed = JSON.parse(t);
            } catch {
            }
          }
        }
        if (k === "type") scheme.type = String(parsed).trim().toLowerCase();
        else scheme.kv[k] = parsed;
      }
    }
    return scheme;
  }
  function parseRouteSection(subPath, tokens2) {
    let method = "";
    let path = "";
    const spaceParts = subPath.match(/^([A-Za-z]+)\s+(.+)$/);
    if (spaceParts) {
      method = spaceParts[1].toUpperCase();
      path = spaceParts[2].trim();
    } else {
      const slashParts = subPath.match(/^([A-Za-z]+)(\/.*)$/);
      if (!slashParts) return null;
      method = slashParts[1].toUpperCase();
      path = slashParts[2].trim();
    }
    if (!path.startsWith("/")) path = "/" + path;
    const route = {
      method,
      path,
      run: [],
      meta: {}
    };
    let inRunBlock = false;
    let runBlockIndent = -1;
    const runLines = [];
    for (const tok of tokens2) {
      if (tok.kind === "BlockHeader" && tok.raw.replace(/:.*/, "") === "run") {
        inRunBlock = true;
        runBlockIndent = -1;
        continue;
      }
      if (inRunBlock) {
        if (tok.kind === "BlockLine" || tok.kind === "BlockHeader") {
          if (runBlockIndent === -1) runBlockIndent = tok.indent;
          runLines.push({ text: tok.raw, indent: tok.indent });
          continue;
        }
      }
      if (!inRunBlock && tok.kind === "KeyValue") {
        const eqIdx = tok.raw.indexOf("=");
        if (eqIdx !== -1) {
          const k = tok.raw.slice(0, eqIdx).trim();
          const v = tok.raw.slice(eqIdx + 1).trim();
          if (k === "expect") route.expect = v;
          else route.meta[k] = v;
        }
      }
    }
    if (runLines.length > 0) {
      route.run = parseRunSteps(runLines, runBlockIndent === -1 ? runLines[0]?.indent ?? 4 : runBlockIndent);
    }
    return route;
  }

  // ../rune-emulator/src/engine/context.ts
  function anonymousAuth() {
    return {
      authenticated: false,
      scheme: "",
      type: "anonymous",
      sub: "",
      roles: [],
      scopes: [],
      claims: {}
    };
  }
  function createRequestContext(req, pathParams, schemas, fileStore, memoryStore, auth = anonymousAuth()) {
    let parsedBody = null;
    if (typeof req.body === "string" && req.body.trim().length > 0) {
      const t = req.body.trim();
      if (t.startsWith("{") || t.startsWith("[")) {
        try {
          parsedBody = JSON.parse(t);
        } catch {
          parsedBody = null;
        }
      }
    }
    return {
      method: req.method,
      path: req.path,
      pathParams,
      body: req.body ?? null,
      parsedBody,
      auth,
      state: {},
      logs: [],
      response: null,
      schemas,
      fileStore,
      memoryStore
    };
  }
  function buildScopeFromContext(ctx2) {
    return {
      ...ctx2.state,
      auth: ctx2.auth,
      body: ctx2.parsedBody ?? ctx2.body,
      path: {
        params: ctx2.pathParams
      },
      // Also expose path params at the top level (e.g. {id} in the path)
      ...ctx2.pathParams
    };
  }

  // ../rune-emulator/src/engine/evaluate.ts
  var MAX_DEPTH = 64;
  var coreCache = /* @__PURE__ */ new Map();
  function compiledCore(source) {
    if (coreCache.has(source)) return coreCache.get(source);
    const compiled = compileCoreExpression(source);
    if (coreCache.size >= 512) coreCache.delete(coreCache.keys().next().value);
    coreCache.set(source, compiled);
    return compiled;
  }
  function valueToString(v) {
    if (v === null || v === void 0) return "";
    if (typeof v === "object") return JSON.stringify(v);
    return String(v);
  }
  function normalizeLiteral(s) {
    const t = s.trim();
    if (t.startsWith('"') && t.endsWith('"') || t.startsWith("'") && t.endsWith("'")) {
      try {
        return JSON.parse(t);
      } catch (_) {
        return t.slice(1, -1).replace(/\\"/g, '"').replace(/\\'/g, "'").replace(/\\\\/g, "\\");
      }
    }
    return t;
  }
  function splitTopLevel(s, delim) {
    const results = [];
    let depth = 0;
    let inStr = false;
    let strChar = "";
    let escaped = false;
    let start = 0;
    const dLen = delim.length;
    for (let i = 0; i < s.length; i++) {
      const ch = s[i];
      if (inStr) {
        if (escaped) {
          escaped = false;
        } else if (ch === "\\") {
          escaped = true;
        } else if (ch === strChar) {
          inStr = false;
        }
        continue;
      }
      if (ch === '"' || ch === "'") {
        inStr = true;
        strChar = ch;
        continue;
      }
      if (ch === "(" || ch === "[" || ch === "{") {
        depth++;
        continue;
      }
      if (ch === ")" || ch === "]" || ch === "}") {
        depth--;
        continue;
      }
      if (depth === 0 && s.slice(i, i + dLen) === delim) {
        results.push(s.slice(start, i));
        start = i + dLen;
        i += dLen - 1;
      }
    }
    results.push(s.slice(start));
    return results;
  }
  function includesTopLevel(s, delim) {
    return splitTopLevel(s, delim).length > 1;
  }
  function splitPathSegments(expr) {
    const segs = [];
    let i = 0;
    let current = "";
    while (i < expr.length) {
      const ch = expr[i];
      if (ch === ".") {
        if (expr.slice(i, i + 4) === "[].(") {
          if (current) {
            segs.push(current);
            current = "";
          }
          const close = expr.indexOf(")", i + 4);
          if (close !== -1) {
            segs.push(expr.slice(i + 1, close + 1));
            i = close + 1;
          } else {
            i++;
          }
          continue;
        }
        if (current) {
          segs.push(current);
          current = "";
        }
        i++;
        continue;
      }
      if (ch === "[") {
        if (current) {
          segs.push(current);
          current = "";
        }
        const close = expr.indexOf("]", i + 1);
        if (close !== -1) {
          segs.push(expr.slice(i, close + 1));
          i = close + 1;
        } else {
          i++;
        }
        continue;
      }
      current += ch;
      i++;
    }
    if (current) segs.push(current);
    return segs;
  }
  function resolvePath(expr, scope) {
    const segments = splitPathSegments(expr);
    if (!segments.length) return void 0;
    let current = scope[segments[0]];
    if (current === void 0) return void 0;
    for (let i = 1; i < segments.length; i++) {
      const segment = segments[i];
      if (current === null || current === void 0) return void 0;
      if (Array.isArray(current) && segment === "length") {
        current = current.length;
      } else if (Array.isArray(current) && segment.startsWith("[].(") && segment.endsWith(")")) {
        const condition = segment.slice(4, -1);
        const match = current.find((item) => {
          const innerScope = Object.assign({}, scope, { it: item });
          return Boolean(evaluateExpression(condition, innerScope, 0));
        });
        if (match !== void 0) current = match;
        else return void 0;
      } else if (segment.startsWith("[") && segment.endsWith("]")) {
        const innerExpr = segment.slice(1, -1);
        const lookup = evaluateExpression(innerExpr, scope, 0);
        current = current[valueToString(lookup)];
      } else {
        current = current[segment];
      }
    }
    return current;
  }
  function tryParseLiteral(expr) {
    const t = expr.trim();
    if (t === "") return void 0;
    if (t === "true") return true;
    if (t === "false") return false;
    if (t === "null") return null;
    if (!Number.isNaN(Number(t)) && /^-?\d+(\.\d+)?$/.test(t)) return Number(t);
    if (t.startsWith('"') && t.endsWith('"') || t.startsWith("'") && t.endsWith("'")) {
      return normalizeLiteral(t);
    }
    if (t.startsWith("[") || t.startsWith("{")) {
      try {
        return JSON.parse(t);
      } catch (_) {
        return void 0;
      }
    }
    return void 0;
  }
  function resolveValue(expr, scope) {
    const lit = tryParseLiteral(expr);
    if (lit !== void 0) return lit;
    const path = resolvePath(expr, scope);
    if (path !== void 0) return path;
    return normalizeLiteral(expr);
  }
  function evaluateObjectLiteral(expr, scope, depth) {
    const inner = expr.trim().slice(1, -1).trim();
    if (!inner) return {};
    const pairs = splitTopLevel(inner, ",");
    const obj = {};
    for (const pair of pairs) {
      const trimmedPair = pair.trim();
      if (!trimmedPair) continue;
      const colonParts = splitTopLevel(trimmedPair, ":");
      if (colonParts.length >= 2) {
        const keyPart = colonParts[0].trim().replace(/^["']|["']$/g, "");
        const valPart = colonParts.slice(1).join(":").trim();
        obj[keyPart] = evaluateExpression(valPart, scope, depth + 1);
      }
    }
    return obj;
  }
  function evaluateArrayLiteral(expr, scope, depth) {
    const inner = expr.trim().slice(1, -1).trim();
    if (!inner) return [];
    const items = splitTopLevel(inner, ",");
    const arr = [];
    for (const item of items) {
      const trimmed = item.trim();
      if (!trimmed) continue;
      arr.push(evaluateExpression(trimmed, scope, depth + 1));
    }
    return arr;
  }
  function evaluateExpression(expr, scope, depth = 0) {
    if (depth > MAX_DEPTH) return void 0;
    const next2 = depth + 1;
    let t = String(expr ?? "").trim();
    if (!t) return void 0;
    if (/^[A-Za-z_$][\w$]*(?:\.[A-Za-z_$][\w$]*|\[\d+\])*$/.test(t) && !["true", "false", "null"].includes(t)) return resolveValue(t, scope);
    const core = compiledCore(t);
    if (core) return core(scope);
    while (t.startsWith("(") && t.endsWith(")")) {
      let d = 0;
      let matched = true;
      for (let i = 0; i < t.length - 1; i++) {
        if (t[i] === "(") d++;
        if (t[i] === ")") d--;
        if (d === 0) {
          matched = false;
          break;
        }
      }
      if (!matched) break;
      t = t.slice(1, -1).trim();
    }
    if (t.startsWith("!")) {
      return !Boolean(evaluateExpression(t.slice(1).trim(), scope, next2));
    }
    const methodMatch = t.match(
      /^(.+?)\.(any|filter|find|find-index|max|min|sum|mask)(?:\(([^)]*)\)|\s+(.+?))(?:\.(length))?$/
    );
    if (methodMatch) {
      const [, receiver, method, parenArgs, spaceArgs, trailingProp] = methodMatch;
      const argsStr = (parenArgs !== void 0 ? parenArgs : spaceArgs ?? "").trim();
      const collection = evaluateExpression(receiver, scope, next2);
      let result = void 0;
      if (Array.isArray(collection)) {
        if (method === "mask") {
          const player = valueToString(evaluateExpression(argsStr, scope, next2));
          result = collection.reduce((acc, cell, i) => {
            return valueToString(cell) === player ? acc | 1 << i : acc;
          }, 0);
        } else if (method === "any" || method === "filter" || method === "find" || method === "find-index") {
          const arrowMatch = argsStr.match(/^(\w+)\s*=>\s*(.+)$/);
          const [paramName, predExpr] = arrowMatch ? [arrowMatch[1], arrowMatch[2]] : ["it", argsStr];
          if (method === "any") {
            result = collection.some((item) => {
              return Boolean(evaluateExpression(predExpr, Object.assign({}, scope, { [paramName]: item }), next2));
            });
          } else if (method === "filter") {
            result = collection.filter((item) => {
              return Boolean(evaluateExpression(predExpr, Object.assign({}, scope, { [paramName]: item }), next2));
            });
          } else if (method === "find") {
            result = collection.find((item) => {
              return Boolean(evaluateExpression(predExpr, Object.assign({}, scope, { [paramName]: item }), next2));
            }) ?? null;
          } else if (method === "find-index") {
            result = collection.findIndex((item) => {
              return Boolean(evaluateExpression(predExpr, Object.assign({}, scope, { [paramName]: item }), next2));
            });
          }
        } else if (method === "max") {
          result = collection.reduce((max, item) => {
            const val = evaluateExpression(argsStr, Object.assign({}, scope, { it: item }), next2);
            return max === void 0 || val > max ? val : max;
          }, void 0);
        } else if (method === "min") {
          result = collection.reduce((min, item) => {
            const val = evaluateExpression(argsStr, Object.assign({}, scope, { it: item }), next2);
            return min === void 0 || val < min ? val : min;
          }, void 0);
        } else if (method === "sum") {
          result = collection.reduce((sum, item) => {
            return sum + Number(evaluateExpression(argsStr, Object.assign({}, scope, { it: item }), next2) ?? 0);
          }, 0);
        }
      }
      if (trailingProp === "length" && result !== void 0 && typeof result.length !== "undefined") {
        return result.length;
      }
      return result;
    }
    if (includesTopLevel(t, " ? ")) {
      const parts = splitTopLevel(t, " ? ");
      const condition = parts[0];
      const rest = parts.slice(1).join(" ? ");
      if (includesTopLevel(rest, " : ")) {
        const colonParts = splitTopLevel(rest, " : ");
        return Boolean(evaluateExpression(condition, scope, next2)) ? evaluateExpression(colonParts[0], scope, next2) : evaluateExpression(colonParts.slice(1).join(" : "), scope, next2);
      }
    }
    if (includesTopLevel(t, " or ")) {
      return splitTopLevel(t, " or ").some((p) => Boolean(evaluateExpression(p, scope, next2)));
    }
    if (includesTopLevel(t, " and ")) {
      return splitTopLevel(t, " and ").every((p) => Boolean(evaluateExpression(p, scope, next2)));
    }
    if (includesTopLevel(t, " != ")) {
      const [l, r] = splitTopLevel(t, " != ");
      return valueToString(evaluateExpression(l, scope, next2)) !== valueToString(evaluateExpression(r, scope, next2));
    }
    if (includesTopLevel(t, " == ")) {
      const [l, r] = splitTopLevel(t, " == ");
      return valueToString(evaluateExpression(l, scope, next2)) === valueToString(evaluateExpression(r, scope, next2));
    }
    if (includesTopLevel(t, " >= ")) {
      const [l, r] = splitTopLevel(t, " >= ");
      return evaluateExpression(l, scope, next2) >= evaluateExpression(r, scope, next2);
    }
    if (includesTopLevel(t, " <= ")) {
      const [l, r] = splitTopLevel(t, " <= ");
      return evaluateExpression(l, scope, next2) <= evaluateExpression(r, scope, next2);
    }
    if (includesTopLevel(t, " > ")) {
      const [l, r] = splitTopLevel(t, " > ");
      return evaluateExpression(l, scope, next2) > evaluateExpression(r, scope, next2);
    }
    if (includesTopLevel(t, " < ")) {
      const [l, r] = splitTopLevel(t, " < ");
      return evaluateExpression(l, scope, next2) < evaluateExpression(r, scope, next2);
    }
    if (includesTopLevel(t, " + ")) {
      return splitTopLevel(t, " + ").reduce((acc, part, idx) => {
        const val = evaluateExpression(part, scope, next2);
        if (idx === 0) return val;
        if (typeof acc === "number" && typeof val === "number") return acc + val;
        return `${valueToString(acc)}${valueToString(val)}`;
      }, void 0);
    }
    if (includesTopLevel(t, " - ")) {
      const parts = splitTopLevel(t, " - ");
      const first = evaluateExpression(parts[0], scope, next2);
      return parts.slice(1).reduce((acc, p) => acc - evaluateExpression(p, scope, next2), first);
    }
    if (includesTopLevel(t, " * ")) {
      const parts = splitTopLevel(t, " * ");
      return parts.reduce((acc, p, idx) => {
        const val = evaluateExpression(p, scope, next2);
        return idx === 0 ? val : acc * val;
      }, 1);
    }
    if (includesTopLevel(t, " / ")) {
      const parts = splitTopLevel(t, " / ");
      const first = evaluateExpression(parts[0], scope, next2);
      return parts.slice(1).reduce((acc, p) => acc / evaluateExpression(p, scope, next2), first);
    }
    if (includesTopLevel(t, " & ")) {
      const parts = splitTopLevel(t, " & ");
      if (parts.length === 2) {
        return evaluateExpression(parts[0], scope, next2) & evaluateExpression(parts[1], scope, next2);
      }
    }
    if (t.startsWith("full ")) {
      const collection = evaluateExpression(t.slice(5), scope, next2);
      return Array.isArray(collection) && collection.every((item) => valueToString(item) !== "");
    }
    if (t.startsWith("swap ")) {
      const tokens2 = t.split(/\s+/);
      const current = valueToString(evaluateExpression(tokens2[1], scope, next2));
      const left = valueToString(evaluateExpression(tokens2[2], scope, next2));
      const right = valueToString(evaluateExpression(tokens2[3], scope, next2));
      return current === left ? right : left;
    }
    if (t.startsWith("{") && t.endsWith("}")) {
      return evaluateObjectLiteral(t, scope, next2);
    }
    if (t.startsWith("[") && t.endsWith("]")) {
      return evaluateArrayLiteral(t, scope, next2);
    }
    return resolveValue(t, scope);
  }

  // ../rune-emulator/src/engine/summarize.ts
  var SUMMARIZE_USAGE = "summarize: expected <records> by <group-path> [sum|avg|min|max|median|distinct|first|last <value-path>]";
  function validPath(path) {
    return Boolean(path) && path.split(".").every(Boolean);
  }
  function field(row, path) {
    let value = row;
    for (const key2 of path.split(".")) {
      if (value === null || typeof value !== "object" || Array.isArray(value) || !Object.prototype.hasOwnProperty.call(value, key2)) return void 0;
      value = value[key2];
    }
    return value;
  }
  function numeric(value) {
    if (value === null || value === void 0 || typeof value === "string" && !value.trim()) return null;
    if (typeof value === "string" && /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(value.trim())) value = Number(value);
    if (typeof value !== "number" || !Number.isFinite(value)) throw new Error("invalid number");
    return value;
  }
  function summarize(records, groupPath, operation, valuePath) {
    if (!validPath(groupPath) || operation !== void 0 && (!["sum", "avg", "min", "max", "median", "distinct", "first", "last"].includes(operation) || !validPath(valuePath ?? ""))) {
      throw new Error(SUMMARIZE_USAGE);
    }
    if (!Array.isArray(records)) throw new Error("summarize: source must be a list of records");
    const groups2 = /* @__PURE__ */ new Map();
    records.forEach((row, index2) => {
      if (row === null || typeof row !== "object" || Array.isArray(row)) {
        throw new Error(`summarize: row ${index2 + 1} must be a record`);
      }
      const key2 = field(row, groupPath) ?? null;
      if (key2 !== null && !["string", "number", "boolean"].includes(typeof key2) || typeof key2 === "number" && !Number.isFinite(key2)) {
        throw new Error(`summarize: row ${index2 + 1} group field '${groupPath}' must be a scalar`);
      }
      let group = groups2.get(key2);
      if (!group) {
        group = { group: key2, count: 0, numericCount: 0, total: 0, min: null, max: null, numbers: [], distinct: /* @__PURE__ */ new Set(), selected: null };
        groups2.set(key2, group);
      }
      group.count++;
      if (operation !== void 0) {
        const cell = field(row, valuePath) ?? null;
        if (operation === "first" || operation === "last") {
          if (operation === "last" || group.count === 1) {
            group.selected = JSON.parse(JSON.stringify(cell, (_key, value) => {
              if (typeof value === "number" && !Number.isFinite(value)) {
                throw new Error(`summarize: row ${index2 + 1} field '${valuePath}' must contain only finite JSON numbers`);
              }
              return value;
            }));
          }
          return;
        }
        if (operation === "distinct") {
          if (cell !== null) {
            if (!["string", "number", "boolean"].includes(typeof cell) || typeof cell === "number" && !Number.isFinite(cell)) {
              throw new Error(`summarize: row ${index2 + 1} field '${valuePath}' must be a scalar for distinct`);
            }
            group.distinct.add(cell);
          }
          return;
        }
        let number;
        try {
          number = numeric(cell);
        } catch (_) {
          throw new Error(`summarize: row ${index2 + 1} field '${valuePath}' must be a finite number or numeric string`);
        }
        if (number !== null) {
          group.numericCount++;
          if (operation === "median") group.numbers.push(number);
          group.min = group.min === null ? number : Math.min(group.min, number);
          group.max = group.max === null ? number : Math.max(group.max, number);
          if (operation === "sum" || operation === "avg") {
            group.total += number;
            if (!Number.isFinite(group.total)) throw new Error(`summarize: ${operation} overflow for field '${valuePath}'`);
          }
        }
      }
    });
    return [...groups2.values()].map((group) => {
      const result = { group: group.group, count: group.count };
      if (operation !== void 0) {
        switch (operation) {
          case "sum":
            result.sum = group.total;
            break;
          case "avg":
            result.avg = group.numericCount ? group.total / group.numericCount : null;
            break;
          case "min":
            result.min = group.min;
            break;
          case "max":
            result.max = group.max;
            break;
          case "distinct":
            result.distinct = group.distinct.size;
            break;
          case "first":
          case "last":
            result[operation] = group.selected;
            break;
          case "median": {
            group.numbers.sort((a, b) => a < b ? -1 : a > b ? 1 : 0);
            const middle = Math.floor(group.numbers.length / 2);
            if (!group.numbers.length) result.median = null;
            else if (group.numbers.length % 2) result.median = group.numbers[middle];
            else {
              const lower = group.numbers[middle - 1], upper = group.numbers[middle];
              result.median = lower < 0 === upper < 0 ? lower + (upper - lower) / 2 : (lower + upper) / 2;
            }
            break;
          }
        }
      }
      return result;
    });
  }

  // ../shared/list_map.ts
  function listMap(list, path) {
    if (!Array.isArray(list)) throw new Error("list.map requires an array");
    if (typeof path !== "string" || path.split(".").some((part) => !part || /\s/.test(part))) {
      throw new Error("list.map requires a dotted field path");
    }
    const segments = path.split(".");
    return Array.from(list, (item, index2) => {
      let current = item;
      for (const segment of segments) {
        if (current === null || typeof current !== "object" || Array.isArray(current) || !Object.prototype.hasOwnProperty.call(current, segment)) {
          throw new Error(`list.map: missing field at index ${index2}`);
        }
        current = current[segment];
        if (current === void 0) throw new Error(`list.map: missing field at index ${index2}`);
      }
      return current;
    });
  }

  // ../rune-emulator/src/engine/builtins.ts
  var RESPONDED = /* @__PURE__ */ Symbol("RESPONDED");
  function expandPlaceholders(template, scope) {
    return template.replace(/\{([^}]+)\}/g, (_match, expr) => {
      const val = evaluateExpression(expr.trim(), scope);
      return val !== void 0 ? valueToString(val) : `{${expr}}`;
    });
  }
  function interpolateResponse(template, scope) {
    return template.replace(/\\[{}]|\{([^{}]+)\}/g, (whole, expression) => {
      if (expression === void 0) return whole.slice(1);
      const expr = expression.trim();
      const pretty = /^pretty (.+)$/.exec(expr);
      const path = pretty ? pretty[1].trim() : expr;
      const value = path === "null" ? null : tryParseLiteral(path) ?? resolvePath(path, scope);
      if (value === void 0) return whole;
      if (pretty) return JSON.stringify(value, null, 2);
      return value === null ? "null" : valueToString(value);
    });
  }
  function validate(args, ctx2) {
    if (!args.length) return;
    const firstArg = args[0];
    const scope = buildScopeFromContext(ctx2);
    const schemaRef = args.find((a) => a.startsWith("#"));
    if (schemaRef) {
      const schemaName = schemaRef.slice(1);
      const schema = ctx2.schemas[schemaName];
      const dataExpr = args.filter((a) => !a.startsWith("#")).join(" ");
      const data = evaluateExpression(dataExpr || firstArg, scope);
      if (!schema || !data || typeof data !== "object") {
        ctx2.response = {
          status: 400,
          body: schema ? `Invalid data for schema ${schemaName}` : `Unknown schema: ${schemaName}`,
          logs: ctx2.logs
        };
        return;
      }
      for (const [field2, fieldType] of Object.entries(schema.fields)) {
        if (!(field2 in data)) {
          ctx2.response = {
            status: 400,
            body: `Missing required field: ${field2}`,
            logs: ctx2.logs
          };
          return;
        }
        const val = data[field2];
        if (fieldType === "number" && typeof val !== "number" && isNaN(Number(val))) {
          ctx2.response = {
            status: 400,
            body: `Field ${field2} must be a number`,
            logs: ctx2.logs
          };
          return;
        }
      }
      return;
    }
    const msgArg = args.find((a) => a.startsWith('"') || a.startsWith("'"));
    const conditionParts = args.filter((a) => a !== msgArg);
    const condition = conditionParts.join(" ");
    const message = msgArg ? msgArg.slice(1, -1) : "Validation failed";
    if (!Boolean(evaluateExpression(condition, scope))) {
      ctx2.response = {
        status: 400,
        body: message,
        logs: ctx2.logs
      };
    }
  }
  function parseCsvKey(arg) {
    return arg.replace(/^["']|["']$/g, "");
  }
  function executeBuiltin(name2, args, ctx2, assignTarget) {
    const scope = buildScopeFromContext(ctx2);
    if (name2 === "log") {
      const raw = args.map((a) => a.replace(/^["']|["']$/g, "")).join(" ");
      const expanded = expandPlaceholders(raw, scope);
      ctx2.logs.push(expanded);
      return void 0;
    }
    if (name2 === "respond" || name2 === "return") {
      let status = 200;
      let bodyExpr;
      if (args.length >= 2 && /^\d{3}$/.test(args[0])) {
        status = Number(args[0]);
        bodyExpr = args.slice(1).join(" ");
      } else {
        bodyExpr = args.join(" ");
      }
      const evaluated = evaluateExpression(bodyExpr, scope);
      const quoted = bodyExpr.startsWith('"') && bodyExpr.endsWith('"');
      const isMessage = quoted || resolvePath(bodyExpr, scope) === void 0;
      const body = name2 === "respond" && isMessage && typeof evaluated === "string" ? interpolateResponse(evaluated, scope) : evaluated;
      ctx2.response = { status, body, logs: ctx2.logs };
      return RESPONDED;
    }
    if (name2 === "parse-json") {
      const sourceExpr = args[0];
      let rawStr;
      if (sourceExpr) {
        const val = evaluateExpression(sourceExpr, scope);
        rawStr = typeof val === "string" ? val : JSON.stringify(val);
      } else {
        rawStr = ctx2.body ?? "";
      }
      let parsed;
      try {
        parsed = JSON.parse(rawStr);
      } catch (_) {
        try {
          parsed = JSON.parse(rawStr.replace(/\\"/g, '"'));
        } catch (_2) {
          parsed = rawStr;
        }
      }
      if (assignTarget) {
        ctx2.state[assignTarget] = parsed;
      } else {
        ctx2.parsedBody = parsed;
        ctx2.state["body"] = parsed;
      }
      return parsed;
    }
    if (name2 === "validate") {
      validate(args, ctx2);
      if (ctx2.response) return RESPONDED;
      return void 0;
    }
    if (name2 === "csv.read") {
      const filename = parseCsvKey(args[0] ?? "");
      const data = ctx2.fileStore[filename] ?? [];
      if (assignTarget) ctx2.state[assignTarget] = data;
      return data;
    }
    if (name2 === "csv.write") {
      const filename = parseCsvKey(args[0] ?? "");
      const dataExpr = args[1] ?? "";
      const data = evaluateExpression(dataExpr, scope);
      ctx2.fileStore[filename] = Array.isArray(data) ? data : [];
      return void 0;
    }
    if (name2 === "csv.append") {
      const filename = parseCsvKey(args[0] ?? "");
      const dataExpr = args.slice(1).join(" ");
      const row = evaluateExpression(dataExpr, scope);
      if (!ctx2.fileStore[filename]) ctx2.fileStore[filename] = [];
      ctx2.fileStore[filename].push(row);
      return void 0;
    }
    if (name2 === "json.read") {
      const filename = parseCsvKey(args[0] ?? "");
      const data = ctx2.fileStore[filename] ?? null;
      if (assignTarget) ctx2.state[assignTarget] = data;
      return data;
    }
    if (name2 === "memory.set" || name2 === "set-memory") {
      if (args.length >= 2) {
        const key2 = parseCsvKey(args[0]);
        const val = evaluateExpression(args.slice(1).join(" "), scope);
        ctx2.memoryStore[key2] = val;
      } else if (args.length === 1) {
        const key2 = args[0];
        const val = ctx2.state[key2];
        ctx2.memoryStore[key2] = val;
      }
      return void 0;
    }
    if (name2 === "memory.get" || name2 === "get-memory") {
      const key2 = parseCsvKey(args[0]);
      const val = ctx2.memoryStore[key2];
      if (assignTarget) ctx2.state[assignTarget] = val;
      return val;
    }
    if (name2 === "memory.del" || name2 === "del-memory") {
      const key2 = parseCsvKey(args[0]);
      delete ctx2.memoryStore[key2];
      return void 0;
    }
    if (name2 === "memory.clear" || name2 === "clear-memory") {
      for (const k of Object.keys(ctx2.memoryStore)) {
        delete ctx2.memoryStore[k];
      }
      return void 0;
    }
    if (name2 === "memory.append") {
      const key2 = parseCsvKey(args[0]);
      const target = ctx2.memoryStore[key2] ?? (ctx2.memoryStore[key2] = []);
      if (!Array.isArray(target)) throw new Error(`Memory '${key2}' is not a list`);
      target.push(evaluateExpression(args.slice(1).join(" "), scope));
      return void 0;
    }
    if (name2 === "append") {
      const targetExpr = args[0];
      const val = evaluateExpression(args.slice(1).join(" "), scope);
      const target = resolvePath(targetExpr, { ...ctx2.state, ...ctx2.pathParams });
      if (Array.isArray(target)) {
        target.push(val);
      }
      return void 0;
    }
    if (name2 === "is-set") {
      const pathExpr = args.join(" ").trim();
      const val = resolvePath(pathExpr, scope);
      const result = val !== void 0 && val !== null;
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "delete") {
      const segments = splitPathSegments(args.join(" "));
      if (segments.length === 1) {
        delete ctx2.state[segments[0]];
      } else {
        const parentExpr = segments.slice(0, -1).join(".");
        const parent2 = resolvePath(parentExpr, scope);
        if (parent2 && typeof parent2 === "object") {
          const finalKey = segments[segments.length - 1];
          if (Array.isArray(parent2) && !isNaN(Number(finalKey))) {
            parent2.splice(Number(finalKey), 1);
          } else {
            delete parent2[finalKey];
          }
        }
      }
      return void 0;
    }
    if (name2 === "stop") {
      ctx2.response = { status: 200, body: null, logs: ctx2.logs };
      return RESPONDED;
    }
    if (name2 === "load-rune") {
      if (assignTarget) ctx2.state[assignTarget] = null;
      return null;
    }
    if (name2 === "to-number") {
      const raw = args.join(" ").trim();
      const val = evaluateExpression(raw, scope);
      const num = Number(val);
      const result = isNaN(num) ? null : num;
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "to-string") {
      const raw = args.join(" ").trim();
      const val = evaluateExpression(raw, scope);
      const result = val !== null && val !== void 0 ? String(val) : "";
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "to-bool") {
      const raw = args.join(" ").trim();
      const val = evaluateExpression(raw, scope);
      const result = typeof val === "string" ? val.toLowerCase() === "true" || val === "1" : Boolean(val);
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "to-json") {
      const raw = args.join(" ").trim();
      const val = evaluateExpression(raw, scope);
      const result = JSON.stringify(val ?? null);
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "str.lower") {
      const val = evaluateExpression(args.join(" ").trim(), scope);
      const result = valueToString(val).toLowerCase();
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "str.trim") {
      const val = evaluateExpression(args.join(" ").trim(), scope);
      const result = valueToString(val).trim();
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "str.contains") {
      const hay = valueToString(evaluateExpression(args[0] ?? "", scope));
      const needle = valueToString(evaluateExpression(args.slice(1).join(" "), scope));
      const result = hay.includes(needle);
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "str.split") {
      const text = valueToString(evaluateExpression(args[0] ?? "", scope));
      const result = args.length >= 2 ? text.split(valueToString(evaluateExpression(args.slice(1).join(" "), scope))) : text.trim() ? text.trim().split(/\s+/) : [];
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "str.join") {
      const list = evaluateExpression(args[0] ?? "", scope);
      const sep = args.length >= 2 ? valueToString(evaluateExpression(args.slice(1).join(" "), scope)) : "";
      const result = Array.isArray(list) ? list.map(valueToString).join(sep) : "";
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "list.sort-by") {
      const list = evaluateExpression(args[0] ?? "", scope);
      const field2 = valueToString(evaluateExpression(args[1] ?? "", scope));
      const dir = args[2] ? valueToString(evaluateExpression(args[2], scope)).toLowerCase() : "asc";
      const mult = dir === "desc" ? -1 : 1;
      const result = Array.isArray(list) ? [...list].sort((a, b) => {
        const av = a && typeof a === "object" ? a[field2] : a;
        const bv = b && typeof b === "object" ? b[field2] : b;
        if (typeof av === "number" && typeof bv === "number") return (av - bv) * mult;
        return valueToString(av).localeCompare(valueToString(bv)) * mult;
      }) : [];
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "list.slice") {
      const list = evaluateExpression(args[0] ?? "", scope);
      const start = Number(evaluateExpression(args[1] ?? "0", scope)) || 0;
      const end = args[2] !== void 0 ? Number(evaluateExpression(args[2], scope)) : void 0;
      const result = Array.isArray(list) ? list.slice(start, end) : [];
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "list.map") {
      if (args.length !== 2) throw new Error("list.map requires an array and a dotted field path");
      const result = listMap(evaluateExpression(args[0], scope), evaluateExpression(args[1], scope));
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "uuid.v4" || name2 === "uuid") {
      const result = "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
        const r = Math.random() * 16 | 0;
        const v = c === "x" ? r : r & 3 | 8;
        return v.toString(16);
      });
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "now") {
      const fmt = (args[0] ?? "").replace(/["']/g, "").toLowerCase();
      const now = /* @__PURE__ */ new Date();
      const result = fmt === "millis" ? now.getTime() : fmt === "unix" || fmt === "seconds" ? Math.floor(now.getTime() / 1e3) : now.toISOString();
      if (assignTarget) ctx2.state[assignTarget] = result;
      return result;
    }
    if (name2 === "summarize") {
      const tokens2 = args.map((arg) => arg.startsWith('"') && arg.endsWith('"') ? arg.slice(1, -1) : arg);
      try {
        if (![3, 5].includes(tokens2.length) || tokens2[1] !== "by") throw new Error(SUMMARIZE_USAGE);
        const records = resolvePath(tokens2[0], scope);
        if (records === void 0) throw new Error(`summarize: source '${tokens2[0]}' was not found`);
        const result = summarize(records, tokens2[2], tokens2[3], tokens2[4]);
        if (assignTarget) ctx2.state[assignTarget] = result;
        ctx2.state.___last_exec_result___ = result;
        return result;
      } catch (error) {
        ctx2.response = { status: 500, body: error.message, logs: ctx2.logs };
        return RESPONDED;
      }
    }
    ctx2.logs.push(`[emulator] Unknown builtin: ${name2}`);
    return void 0;
  }
  var KNOWN_BUILTINS = /* @__PURE__ */ new Set([
    "log",
    "respond",
    "return",
    "parse-json",
    "validate",
    "csv.read",
    "csv.write",
    "csv.append",
    "json.read",
    "json.write",
    "memory.set",
    "memory.get",
    "memory.clear",
    "memory.del",
    "set-memory",
    "get-memory",
    "clear-memory",
    "del-memory",
    "append",
    "memory.append",
    "load-rune",
    "is-set",
    "delete",
    "stop",
    "to-number",
    "to-string",
    "to-bool",
    "to-json",
    "uuid.v4",
    "uuid",
    "now",
    "summarize",
    "str.lower",
    "str.trim",
    "str.contains",
    "str.split",
    "str.join",
    "list.sort-by",
    "list.slice",
    "list.map"
  ]);
  function isBuiltin(name2) {
    return KNOWN_BUILTINS.has(name2);
  }

  // ../rune-emulator/src/engine/executor.ts
  function assignPath(pathExpr, value, ctx2) {
    const scope = buildScopeFromContext(ctx2);
    if (pathExpr.includes("[]")) {
      assignCoreTarget(parseCoreExpression(pathExpr), value, scope);
      return;
    }
    const segments = splitPathSegments(pathExpr);
    if (!segments.length) return;
    const baseKey = segments[0];
    if (segments.length === 1) {
      ctx2.state[baseKey] = value;
      return;
    }
    if (ctx2.state[baseKey] === void 0) ctx2.state[baseKey] = {};
    let current = ctx2.state[baseKey];
    for (let i = 1; i < segments.length - 1; i++) {
      const seg = segments[i];
      if (seg.startsWith("[") && seg.endsWith("]")) {
        const lookup = evaluateExpression(seg.slice(1, -1), scope);
        const key2 = Array.isArray(current) ? Number(lookup) : valueToString(lookup);
        if (current[key2] === void 0) {
          current[key2] = {};
        }
        current = current[key2];
      } else {
        if (current[seg] === void 0) {
          current[seg] = {};
        }
        current = current[seg];
      }
    }
    const finalKey = segments[segments.length - 1];
    if (finalKey.startsWith("[") && finalKey.endsWith("]")) {
      const lookup = evaluateExpression(finalKey.slice(1, -1), scope);
      const key2 = Array.isArray(current) ? Number(lookup) : valueToString(lookup);
      current[key2] = value;
    } else {
      current[finalKey] = value;
    }
  }
  function executeAssignment(step, ctx2) {
    const rhs = step.rhs;
    const firstToken = rhs.split(/\s+/)[0];
    if (isBuiltin(firstToken)) {
      const restStr = rhs.slice(firstToken.length).trim();
      const args = parseBuiltinArgs(restStr);
      const result = executeBuiltin(firstToken, args, ctx2, step.lhs);
      if (result === RESPONDED) return false;
      if (result !== void 0) {
        ctx2.state[step.lhs] = result;
      }
      return true;
    }
    const pushMatch = rhs.match(/^(.+?)\.push\((.+)\)$/);
    if (pushMatch) {
      const scope2 = buildScopeFromContext(ctx2);
      const collectionPath = pushMatch[1].trim();
      const argExpr = pushMatch[2].trim();
      const collection = resolvePath(collectionPath, { ...ctx2.state, ...ctx2.pathParams });
      if (Array.isArray(collection)) {
        const val = evaluateExpression(argExpr, scope2);
        collection.push(val);
        assignPath(collectionPath, collection, ctx2);
      }
      return true;
    }
    const scope = buildScopeFromContext(ctx2);
    const value = evaluateExpression(rhs, scope);
    assignPath(step.lhs, value, ctx2);
    return true;
  }
  function executeBuiltinStep(step, ctx2) {
    const result = executeBuiltin(step.name, step.args, ctx2);
    return result !== RESPONDED;
  }
  function executeIfStep(step, ctx2) {
    const scope = buildScopeFromContext(ctx2);
    const condResult = evaluateExpression(step.condition, scope);
    if (Boolean(condResult)) {
      return executeSteps(step.body, ctx2);
    }
    return true;
  }
  function executeForStep(step, ctx2) {
    const scope = buildScopeFromContext(ctx2);
    const iterable = evaluateExpression(step.iterable, scope);
    if (!Array.isArray(iterable)) return true;
    for (const item of iterable) {
      ctx2.state[step.variable] = item;
      if (!executeSteps(step.body, ctx2)) return false;
    }
    return true;
  }
  function executeRawStep(text, ctx2) {
    const pushMatch = text.match(/^(.+?)\.push\((.+)\)$/);
    if (pushMatch) {
      const scope = buildScopeFromContext(ctx2);
      const collectionPath = pushMatch[1].trim();
      const argExpr = pushMatch[2].trim();
      const collection = evaluateExpression(collectionPath, scope);
      if (Array.isArray(collection)) {
        const val = evaluateExpression(argExpr, scope);
        collection.push(val);
        assignPath(collectionPath, collection, ctx2);
      }
      return true;
    }
    const firstToken = text.split(/\s+/)[0];
    if (isBuiltin(firstToken)) {
      const restStr = text.slice(firstToken.length).trim();
      const args = parseBuiltinArgs(restStr);
      const result = executeBuiltin(firstToken, args, ctx2);
      return result !== RESPONDED;
    }
    return true;
  }
  function executeSteps(steps, ctx2) {
    for (const step of steps) {
      if (ctx2.response) return false;
      switch (step.kind) {
        case "assignment":
          if (!executeAssignment(step, ctx2)) return false;
          break;
        case "builtin":
          if (!executeBuiltinStep(step, ctx2)) return false;
          break;
        case "if":
          if (!executeIfStep(step, ctx2)) return false;
          break;
        case "for":
          if (!executeForStep(step, ctx2)) return false;
          break;
        case "raw":
          if (!executeRawStep(step.text, ctx2)) return false;
          break;
      }
    }
    return true;
  }

  // ../rune-emulator/src/engine/auth.ts
  var K256 = new Uint32Array([
    1116352408,
    1899447441,
    3049323471,
    3921009573,
    961987163,
    1508970993,
    2453635748,
    2870763221,
    3624381080,
    310598401,
    607225278,
    1426881987,
    1925078388,
    2162078206,
    2614888103,
    3248222580,
    3835390401,
    4022224774,
    264347078,
    604807628,
    770255983,
    1249150122,
    1555081692,
    1996064986,
    2554220882,
    2821834349,
    2952996808,
    3210313671,
    3336571891,
    3584528711,
    113926993,
    338241895,
    666307205,
    773529912,
    1294757372,
    1396182291,
    1695183700,
    1986661051,
    2177026350,
    2456956037,
    2730485921,
    2820302411,
    3259730800,
    3345764771,
    3516065817,
    3600352804,
    4094571909,
    275423344,
    430227734,
    506948616,
    659060556,
    883997877,
    958139571,
    1322822218,
    1537002063,
    1747873779,
    1955562222,
    2024104815,
    2227730452,
    2361852424,
    2428436474,
    2756734187,
    3204031479,
    3329325298
  ]);
  function utf8Bytes(str) {
    if (typeof TextEncoder !== "undefined") return new TextEncoder().encode(str);
    const out = [];
    for (let i = 0; i < str.length; i++) {
      let c = str.charCodeAt(i);
      if (c < 128) out.push(c);
      else if (c < 2048) out.push(192 | c >> 6, 128 | c & 63);
      else out.push(224 | c >> 12, 128 | c >> 6 & 63, 128 | c & 63);
    }
    return new Uint8Array(out);
  }
  function sha256Bytes(data) {
    const bitLen = data.length * 8;
    const paddedLen = Math.ceil((data.length + 9) / 64) * 64;
    const buf = new Uint8Array(paddedLen);
    buf.set(data);
    buf[data.length] = 128;
    const dv = new DataView(buf.buffer);
    dv.setUint32(paddedLen - 8, Math.floor(bitLen / 4294967296), false);
    dv.setUint32(paddedLen - 4, bitLen >>> 0, false);
    let h0 = 1779033703, h1 = 3144134277, h2 = 1013904242, h3 = 2773480762;
    let h4 = 1359893119, h5 = 2600822924, h6 = 528734635, h7 = 1541459225;
    const w = new Uint32Array(64);
    for (let off = 0; off < paddedLen; off += 64) {
      for (let i = 0; i < 16; i++) w[i] = dv.getUint32(off + i * 4, false);
      for (let i = 16; i < 64; i++) {
        const s0 = (w[i - 15] >>> 7 | w[i - 15] << 25) ^ (w[i - 15] >>> 18 | w[i - 15] << 14) ^ w[i - 15] >>> 3;
        const s1 = (w[i - 2] >>> 17 | w[i - 2] << 15) ^ (w[i - 2] >>> 19 | w[i - 2] << 13) ^ w[i - 2] >>> 10;
        w[i] = w[i - 16] + s0 + w[i - 7] + s1 >>> 0;
      }
      let a = h0, b = h1, c = h2, d = h3, e = h4, f = h5, g = h6, h = h7;
      for (let i = 0; i < 64; i++) {
        const S1 = (e >>> 6 | e << 26) ^ (e >>> 11 | e << 21) ^ (e >>> 25 | e << 7);
        const ch = e & f ^ ~e & g;
        const t1 = h + S1 + ch + K256[i] + w[i] >>> 0;
        const S0 = (a >>> 2 | a << 30) ^ (a >>> 13 | a << 19) ^ (a >>> 22 | a << 10);
        const maj = a & b ^ a & c ^ b & c;
        const t2 = S0 + maj >>> 0;
        h = g;
        g = f;
        f = e;
        e = d + t1 >>> 0;
        d = c;
        c = b;
        b = a;
        a = t1 + t2 >>> 0;
      }
      h0 = h0 + a >>> 0;
      h1 = h1 + b >>> 0;
      h2 = h2 + c >>> 0;
      h3 = h3 + d >>> 0;
      h4 = h4 + e >>> 0;
      h5 = h5 + f >>> 0;
      h6 = h6 + g >>> 0;
      h7 = h7 + h >>> 0;
    }
    const out = new Uint8Array(32);
    const odv = new DataView(out.buffer);
    [h0, h1, h2, h3, h4, h5, h6, h7].forEach((val, idx) => odv.setUint32(idx * 4, val, false));
    return out;
  }
  function hmacSha256Bytes(keyStr, msgStr) {
    let key2 = utf8Bytes(keyStr);
    if (key2.length > 64) key2 = sha256Bytes(key2);
    const block = new Uint8Array(64);
    block.set(key2);
    const ipad = new Uint8Array(64);
    const opad = new Uint8Array(64);
    for (let i = 0; i < 64; i++) {
      ipad[i] = block[i] ^ 54;
      opad[i] = block[i] ^ 92;
    }
    const msg = utf8Bytes(msgStr);
    const inner = new Uint8Array(64 + msg.length);
    inner.set(ipad);
    inner.set(msg, 64);
    const innerHash = sha256Bytes(inner);
    const outer = new Uint8Array(96);
    outer.set(opad);
    outer.set(innerHash, 64);
    return sha256Bytes(outer);
  }
  function bytesToHex(bytes) {
    let out = "";
    for (let i = 0; i < bytes.length; i++) out += bytes[i].toString(16).padStart(2, "0");
    return out;
  }
  var B64_CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  function bytesToBase64(bytes) {
    let out = "";
    for (let i = 0; i < bytes.length; i += 3) {
      const a = bytes[i];
      const b = i + 1 < bytes.length ? bytes[i + 1] : 0;
      const c = i + 2 < bytes.length ? bytes[i + 2] : 0;
      const n = a << 16 | b << 8 | c;
      out += B64_CHARS[n >>> 18 & 63];
      out += B64_CHARS[n >>> 12 & 63];
      out += i + 1 < bytes.length ? B64_CHARS[n >>> 6 & 63] : "=";
      out += i + 2 < bytes.length ? B64_CHARS[n & 63] : "=";
    }
    return out;
  }
  function base64ToString(b64) {
    const clean = b64.replace(/-/g, "+").replace(/_/g, "/").replace(/\s+/g, "");
    const pad = clean.length % 4 === 0 ? "" : "=".repeat(4 - clean.length % 4);
    const full = clean + pad;
    const bytes = [];
    for (let i = 0; i < full.length; i += 4) {
      const c1 = B64_CHARS.indexOf(full[i]);
      const c2 = B64_CHARS.indexOf(full[i + 1]);
      const c3 = full[i + 2] === "=" ? -1 : B64_CHARS.indexOf(full[i + 2]);
      const c4 = full[i + 3] === "=" ? -1 : B64_CHARS.indexOf(full[i + 3]);
      if (c1 < 0 || c2 < 0) break;
      bytes.push(c1 << 2 | c2 >> 4);
      if (c3 >= 0) bytes.push((c2 & 15) << 4 | c3 >> 2);
      if (c4 >= 0) bytes.push((c3 & 3) << 6 | c4);
    }
    if (typeof TextDecoder !== "undefined") return new TextDecoder().decode(new Uint8Array(bytes));
    return String.fromCharCode(...bytes);
  }
  function base64UrlEncode(bytes) {
    return bytesToBase64(bytes).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
  }
  function hmacSha256Encoded(secret, body, encoding) {
    const digest = hmacSha256Bytes(secret, body);
    return encoding.toLowerCase() === "base64" ? bytesToBase64(digest) : bytesToHex(digest);
  }
  function constantTimeEq(a, b) {
    if (a.length !== b.length) return false;
    let diff = 0;
    for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
    return diff === 0;
  }
  function verifyPassword(supplied, configured) {
    if (configured.startsWith("sha256:")) {
      const expected = configured.slice("sha256:".length).trim().toLowerCase();
      const actual = bytesToHex(sha256Bytes(utf8Bytes(supplied)));
      return constantTimeEq(actual, expected);
    }
    return constantTimeEq(supplied, configured);
  }
  function parseStringList(raw) {
    if (raw == null) return [];
    if (Array.isArray(raw)) {
      return raw.map((v) => String(v).trim()).filter(Boolean);
    }
    const s = String(raw).trim();
    if (!s) return [];
    if (s.startsWith("[") && s.endsWith("]")) {
      try {
        const parsed = JSON.parse(s);
        if (Array.isArray(parsed)) return parsed.map((v) => String(v).trim()).filter(Boolean);
      } catch {
      }
      return s.slice(1, -1).split(",").map((v) => v.trim().replace(/^["']|["']$/g, "")).filter(Boolean);
    }
    return s.split(",").map((v) => v.trim().replace(/^["']|["']$/g, "")).filter(Boolean);
  }
  function headerLookup(headers, name2) {
    if (!headers) return null;
    const target = name2.toLowerCase();
    for (const [k, v] of Object.entries(headers)) {
      if (k.toLowerCase() === target) return v;
    }
    return null;
  }
  function queryLookup(path, name2) {
    const qIdx = path.indexOf("?");
    if (qIdx < 0) return null;
    const qs = path.slice(qIdx + 1);
    for (const pair of qs.split("&")) {
      const eq = pair.indexOf("=");
      const k = eq >= 0 ? decodeURIComponent(pair.slice(0, eq)) : decodeURIComponent(pair);
      if (k === name2) return eq >= 0 ? decodeURIComponent(pair.slice(eq + 1)) : "";
    }
    return null;
  }
  function strVal(v, fallback = "") {
    if (v == null) return fallback;
    return String(v).trim().replace(/^["']|["']$/g, "");
  }
  function numVal(v, fallback) {
    const n = Number(v);
    return Number.isFinite(n) ? n : fallback;
  }
  function signHs256Jwt(payload, secret) {
    const header3 = base64UrlEncode(utf8Bytes(JSON.stringify({ alg: "HS256", typ: "JWT" })));
    const body = base64UrlEncode(utf8Bytes(JSON.stringify(payload)));
    const sig = base64UrlEncode(hmacSha256Bytes(secret, `${header3}.${body}`));
    return `${header3}.${body}.${sig}`;
  }
  function verifyJwtToken(scheme, token) {
    const parts = token.split(".");
    if (parts.length !== 3) return null;
    const [hdrB64, payB64, sigB64] = parts;
    const secret = strVal(scheme.kv.secret);
    if (secret) {
      const expectedSig = base64UrlEncode(hmacSha256Bytes(secret, `${hdrB64}.${payB64}`));
      if (!constantTimeEq(sigB64, expectedSig)) return null;
    }
    let claims;
    try {
      claims = JSON.parse(base64ToString(payB64));
    } catch {
      return null;
    }
    const nowSec = Math.floor(Date.now() / 1e3);
    const leeway = numVal(scheme.kv.leeway, 60);
    if (typeof claims.exp === "number" && nowSec > claims.exp + leeway) return null;
    const iss = strVal(scheme.kv.issuer);
    if (iss && claims.iss !== iss) return null;
    const aud = strVal(scheme.kv.audience);
    if (aud) {
      const okAud = Array.isArray(claims.aud) ? claims.aud.includes(aud) : claims.aud === aud;
      if (!okAud) return null;
    }
    const rolesClaim = strVal(scheme.kv.roles_claim, "roles");
    const scopesClaim = strVal(scheme.kv.scopes_claim, "scope");
    const rawRoles = claims[rolesClaim];
    const rawScopes = claims[scopesClaim] ?? claims.scopes;
    const roles = Array.isArray(rawRoles) ? rawRoles.map(String) : parseStringList(rawRoles);
    const scopes = Array.isArray(rawScopes) ? rawScopes.map(String) : typeof rawScopes === "string" ? rawScopes.split(/[\s,]+/).map((s) => s.trim()).filter(Boolean) : [];
    return {
      authenticated: true,
      scheme: scheme.name,
      type: "jwt",
      sub: String(claims.sub ?? ""),
      roles,
      scopes,
      claims
    };
  }
  function tryHandleTokenEndpoint(authSchemes, req) {
    if (req.method.toUpperCase() !== "POST") return null;
    const cleanPath = req.path.split("?")[0].replace(/\/$/, "") || "/";
    for (const scheme of Object.values(authSchemes)) {
      if (scheme.type !== "jwt") continue;
      const ep = strVal(scheme.kv.token_endpoint).replace(/\/$/, "");
      if (!ep || ep !== cleanPath) continue;
      let username = "";
      let password = "";
      const authHdr = headerLookup(req.headers, "authorization");
      if (authHdr && authHdr.toLowerCase().startsWith("basic ")) {
        const decoded = base64ToString(authHdr.slice(6).trim());
        const colon = decoded.indexOf(":");
        if (colon >= 0) {
          username = decoded.slice(0, colon);
          password = decoded.slice(colon + 1);
        }
      } else if (req.body) {
        try {
          const parsed = JSON.parse(req.body);
          username = String(parsed.username ?? "");
          password = String(parsed.password ?? "");
        } catch {
        }
      }
      const users = scheme.users.slice();
      if (users.length === 0 && scheme.kv.username) {
        users.push({
          username: strVal(scheme.kv.username),
          password: strVal(scheme.kv.password),
          roles: parseStringList(scheme.kv.roles),
          scopes: parseStringList(scheme.kv.scopes)
        });
      }
      const matched = users.find(
        (u) => strVal(u.username) === username && verifyPassword(password, strVal(u.password))
      );
      if (!matched) {
        return {
          status: 401,
          headers: {
            "Content-Type": "application/json",
            "WWW-Authenticate": `Basic realm="${scheme.name}"`
          },
          body: { error: "Invalid credentials" },
          auth: anonymousAuth(),
          logs: []
        };
      }
      const expSec = numVal(scheme.kv.expiration ?? scheme.kv.token_expiry, 3600);
      const nowSec = Math.floor(Date.now() / 1e3);
      const roles = parseStringList(matched.roles);
      const scopes = parseStringList(matched.scopes);
      const payload = {
        sub: username,
        iat: nowSec,
        exp: nowSec + expSec,
        roles,
        scope: scopes.join(" "),
        scopes
      };
      const iss = strVal(scheme.kv.issuer);
      const aud = strVal(scheme.kv.audience);
      if (iss) payload.iss = iss;
      if (aud) payload.aud = aud;
      const secret = strVal(scheme.kv.secret, "vectrune-emulator-secret");
      const token = signHs256Jwt(payload, secret);
      return {
        status: 200,
        headers: { "Content-Type": "application/json" },
        body: { token, token_type: "Bearer", expires_in: expSec, sub: username, roles, scopes },
        auth: {
          authenticated: true,
          scheme: scheme.name,
          type: "jwt",
          sub: username,
          roles,
          scopes,
          claims: payload
        },
        logs: []
      };
    }
    return null;
  }
  function authenticateWithScheme(scheme, req) {
    const stype = scheme.type.toLowerCase().replace("-", "_");
    if (stype === "jwt") {
      const hdr = headerLookup(req.headers, "authorization");
      if (!hdr || !hdr.toLowerCase().startsWith("bearer ")) return null;
      return verifyJwtToken(scheme, hdr.slice(7).trim());
    }
    if (stype === "oauth2" || stype === "oauth" || stype === "oidc") {
      const hdr = headerLookup(req.headers, "authorization");
      if (!hdr || !hdr.toLowerCase().startsWith("bearer ")) return null;
      const tok = hdr.slice(7).trim();
      const matched = scheme.tokens.find((t) => constantTimeEq(tok, strVal(t.token)));
      if (matched) {
        const sub = strVal(matched.sub, "oauth2-client");
        const roles = parseStringList(matched.roles);
        const scopes = parseStringList(matched.scopes);
        return {
          authenticated: true,
          scheme: scheme.name,
          type: "oauth2",
          sub,
          roles,
          scopes,
          claims: { active: true, sub }
        };
      }
      if (strVal(scheme.kv.secret)) {
        const jwtRes = verifyJwtToken(scheme, tok);
        if (jwtRes) return { ...jwtRes, type: "oauth2" };
      }
      return null;
    }
    if (stype === "api_key" || stype === "apikey") {
      const hdrName = strVal(scheme.kv.header, "X-API-Key");
      const queryName = strVal(scheme.kv.query);
      const supplied = headerLookup(req.headers, hdrName) ?? (queryName ? queryLookup(req.path, queryName) : null);
      if (!supplied) return null;
      const keys2 = scheme.keys.slice();
      if (keys2.length === 0 && scheme.kv.key) {
        keys2.push({
          key: strVal(scheme.kv.key),
          sub: strVal(scheme.kv.sub, "api-key"),
          roles: parseStringList(scheme.kv.roles),
          scopes: parseStringList(scheme.kv.scopes)
        });
      }
      const matched = keys2.find((k) => constantTimeEq(supplied, strVal(k.key)));
      if (!matched) return null;
      return {
        authenticated: true,
        scheme: scheme.name,
        type: "api_key",
        sub: strVal(matched.sub, "api-key"),
        roles: parseStringList(matched.roles),
        scopes: parseStringList(matched.scopes),
        claims: { header: hdrName }
      };
    }
    if (stype === "basic") {
      const hdr = headerLookup(req.headers, "authorization");
      if (!hdr || !hdr.toLowerCase().startsWith("basic ")) return null;
      const decoded = base64ToString(hdr.slice(6).trim());
      const colon = decoded.indexOf(":");
      if (colon < 0) return null;
      const user = decoded.slice(0, colon);
      const pass = decoded.slice(colon + 1);
      const users = scheme.users.slice();
      if (users.length === 0 && scheme.kv.username) {
        users.push({
          username: strVal(scheme.kv.username),
          password: strVal(scheme.kv.password),
          roles: parseStringList(scheme.kv.roles),
          scopes: parseStringList(scheme.kv.scopes)
        });
      }
      const matched = users.find(
        (u) => strVal(u.username) === user && verifyPassword(pass, strVal(u.password))
      );
      if (!matched) return null;
      return {
        authenticated: true,
        scheme: scheme.name,
        type: "basic",
        sub: user,
        roles: parseStringList(matched.roles),
        scopes: parseStringList(matched.scopes),
        claims: { username: user }
      };
    }
    if (stype === "bearer") {
      const hdr = headerLookup(req.headers, "authorization");
      if (!hdr || !hdr.toLowerCase().startsWith("bearer ")) return null;
      const tok = hdr.slice(7).trim();
      const tokens2 = scheme.tokens.slice();
      if (tokens2.length === 0 && scheme.kv.token) {
        tokens2.push({
          token: strVal(scheme.kv.token),
          sub: strVal(scheme.kv.sub, "bearer-client"),
          roles: parseStringList(scheme.kv.roles),
          scopes: parseStringList(scheme.kv.scopes)
        });
      }
      const matched = tokens2.find((t) => constantTimeEq(tok, strVal(t.token)));
      if (!matched) return null;
      const sub = strVal(matched.sub, "bearer-client");
      return {
        authenticated: true,
        scheme: scheme.name,
        type: "bearer",
        sub,
        roles: parseStringList(matched.roles),
        scopes: parseStringList(matched.scopes),
        claims: { sub }
      };
    }
    if (stype === "hmac" || stype === "webhook") {
      const hdrName = strVal(scheme.kv.header, "X-Webhook-Signature");
      const supplied = headerLookup(req.headers, hdrName);
      if (!supplied) return null;
      const secret = strVal(scheme.kv.secret);
      if (!secret) return null;
      const prefix = strVal(scheme.kv.prefix);
      const encoding = strVal(scheme.kv.encoding, "hex");
      const sigVal = prefix && supplied.startsWith(prefix) ? supplied.slice(prefix.length) : supplied;
      const expected = hmacSha256Encoded(secret, req.body ?? "", encoding);
      if (!constantTimeEq(sigVal.toLowerCase(), expected.toLowerCase()) && !constantTimeEq(sigVal, expected)) {
        return null;
      }
      const sub = strVal(scheme.kv.sub, "webhook-sender");
      return {
        authenticated: true,
        scheme: scheme.name,
        type: "hmac",
        sub,
        roles: parseStringList(scheme.kv.roles),
        scopes: parseStringList(scheme.kv.scopes),
        claims: { verified: true, encoding }
      };
    }
    if (stype === "cookie" || stype === "session") {
      const cookieName = strVal(scheme.kv.cookie_name, "vectrune_session");
      const cookieHdr = headerLookup(req.headers, "cookie");
      if (!cookieHdr) return null;
      let cookieVal = null;
      for (const part of cookieHdr.split(";")) {
        const eq = part.indexOf("=");
        if (eq < 0) continue;
        if (part.slice(0, eq).trim() === cookieName) {
          cookieVal = part.slice(eq + 1).trim();
          break;
        }
      }
      if (!cookieVal) return null;
      const matched = scheme.tokens.find((t) => constantTimeEq(cookieVal, strVal(t.token)));
      if (matched) {
        const sub = strVal(matched.sub, "session-user");
        return {
          authenticated: true,
          scheme: scheme.name,
          type: "cookie",
          sub,
          roles: parseStringList(matched.roles),
          scopes: parseStringList(matched.scopes),
          claims: { cookie: cookieName }
        };
      }
      const secret = strVal(scheme.kv.secret);
      if (secret && cookieVal.includes(".")) {
        const dot = cookieVal.lastIndexOf(".");
        const payloadB64 = cookieVal.slice(0, dot);
        const sig = cookieVal.slice(dot + 1);
        const expected = base64UrlEncode(hmacSha256Bytes(secret, payloadB64));
        if (constantTimeEq(sig, expected)) {
          try {
            const payload = JSON.parse(base64ToString(payloadB64));
            return {
              authenticated: true,
              scheme: scheme.name,
              type: "cookie",
              sub: String(payload.sub ?? "session-user"),
              roles: parseStringList(payload.roles),
              scopes: parseStringList(payload.scopes),
              claims: payload
            };
          } catch {
            return null;
          }
        }
      }
      return null;
    }
    return null;
  }
  function resolveRouteAuthNames(route, app) {
    if (route.meta.auth !== void 0) {
      const list = parseStringList(route.meta.auth);
      if (list.length === 1 && list[0].toLowerCase() === "none") return [];
      return list;
    }
    if (app && app.default_auth !== void 0) {
      const list = parseStringList(app.default_auth);
      if (list.length === 1 && list[0].toLowerCase() === "none") return [];
      return list;
    }
    return [];
  }
  function parseRateLimit(raw) {
    if (raw == null) return null;
    if (raw === false) return "none";
    if (typeof raw === "string") {
      const t = raw.trim();
      if (!t || t.toLowerCase() === "none" || t.toLowerCase() === "false") return "none";
      try {
        const parsed = JSON.parse(t);
        return parseRateLimit(parsed);
      } catch {
        return null;
      }
    }
    if (typeof raw === "object") {
      const obj = raw;
      return {
        requests: Math.max(1, Math.round(numVal(obj.requests, 60))),
        window: Math.max(1, Math.round(numVal(obj.window, 60))),
        key: strVal(obj.key, "ip")
      };
    }
    return null;
  }
  function resolveRateLimitPolicy(route, app) {
    if (route.meta.rate_limit !== void 0) {
      const parsed = parseRateLimit(route.meta.rate_limit);
      return parsed === "none" ? null : parsed;
    }
    if (app && app.rate_limit !== void 0) {
      const parsed = parseRateLimit(app.rate_limit);
      return parsed === "none" ? null : parsed;
    }
    return null;
  }
  var EmulatorRateLimiter = class {
    constructor() {
      this.buckets = /* @__PURE__ */ new Map();
    }
    reset() {
      this.buckets.clear();
    }
    check(routeKey, policy, req, auth) {
      const now = Date.now();
      const winMs = policy.window * 1e3;
      let subjectKey = req.clientIp ?? "127.0.0.1";
      if (policy.key === "global") subjectKey = "global";
      else if (policy.key === "auth") subjectKey = auth.authenticated && auth.sub ? auth.sub : subjectKey;
      else if (policy.key.startsWith("header:")) {
        const hdr = policy.key.slice("header:".length).trim();
        subjectKey = headerLookup(req.headers, hdr) ?? subjectKey;
      }
      const bucketId = `${routeKey}::${subjectKey}`;
      let entry = this.buckets.get(bucketId);
      if (!entry || now - entry.windowStart >= winMs) {
        entry = { count: 0, windowStart: now };
        this.buckets.set(bucketId, entry);
      }
      entry.count += 1;
      const remaining = Math.max(0, policy.requests - entry.count);
      const headers = {
        "X-RateLimit-Limit": String(policy.requests),
        "X-RateLimit-Remaining": String(remaining),
        "X-RateLimit-Window": String(policy.window)
      };
      if (entry.count > policy.requests) {
        const retryAfter = Math.max(1, Math.ceil((entry.windowStart + winMs - now) / 1e3));
        headers["Retry-After"] = String(retryAfter);
        return { allowed: false, headers };
      }
      return { allowed: true, headers };
    }
  };
  function buildCorsHeaders(app, req) {
    if (!app || app.cors === void 0 || app.cors === false) return {};
    const raw = app.cors;
    if (raw === true || raw === "*" || raw === "true") {
      return { "Access-Control-Allow-Origin": "*" };
    }
    const origins = parseStringList(raw);
    if (origins.length === 0) return {};
    const reqOrigin = headerLookup(req.headers, "origin");
    const chosen = reqOrigin && origins.includes(reqOrigin) ? reqOrigin : origins[0];
    return { "Access-Control-Allow-Origin": chosen };
  }
  function enforceRouteAuth(route, app, authSchemes, req) {
    const allowedNames = resolveRouteAuthNames(route, app);
    if (allowedNames.length === 0) {
      return { ok: true, auth: anonymousAuth() };
    }
    let resolved = null;
    let challenge = `Bearer realm="${app?.name || "Vectrune API"}"`;
    for (const name2 of allowedNames) {
      const scheme = authSchemes[name2];
      if (!scheme) continue;
      if (scheme.type.toLowerCase() === "basic") {
        challenge = `Basic realm="${strVal(scheme.kv.realm, "Vectrune API")}"`;
      }
      const ctx2 = authenticateWithScheme(scheme, req);
      if (ctx2) {
        resolved = ctx2;
        break;
      }
    }
    if (!resolved) {
      return {
        ok: false,
        response: {
          status: 401,
          headers: {
            "Content-Type": "application/json",
            "WWW-Authenticate": challenge
          },
          body: { error: "Unauthorized", schemes: allowedNames },
          auth: anonymousAuth(),
          logs: []
        }
      };
    }
    const reqRoles = parseStringList(route.meta.roles);
    if (reqRoles.length > 0 && !reqRoles.some((r) => resolved.roles.includes(r))) {
      return {
        ok: false,
        response: {
          status: 403,
          headers: { "Content-Type": "application/json" },
          body: { error: "Forbidden", required_roles: reqRoles, caller_roles: resolved.roles },
          auth: resolved,
          logs: []
        }
      };
    }
    const reqScopes = parseStringList(route.meta.scopes);
    if (reqScopes.length > 0) {
      const missing = reqScopes.filter((s) => !resolved.scopes.includes(s));
      if (missing.length > 0) {
        return {
          ok: false,
          response: {
            status: 403,
            headers: { "Content-Type": "application/json" },
            body: { error: "Forbidden", missing_scopes: missing, caller_scopes: resolved.scopes },
            auth: resolved,
            logs: []
          }
        };
      }
    }
    return { ok: true, auth: resolved };
  }

  // ../rune-emulator/src/engine/mock-api.ts
  function matchPath(pattern, requestPath) {
    const normPattern = pattern.replace(/\/$/, "") || "/";
    const normRequest = requestPath.split("?")[0].replace(/\/$/, "") || "/";
    const patternParts = normPattern.split("/");
    const requestParts = normRequest.split("/");
    if (patternParts.length !== requestParts.length) return null;
    const params = {};
    for (let i = 0; i < patternParts.length; i++) {
      const pat = patternParts[i];
      const req = requestParts[i];
      if (pat.startsWith("{") && pat.endsWith("}")) {
        const paramName = pat.slice(1, -1);
        params[paramName] = req;
      } else if (pat.toLowerCase() !== req.toLowerCase()) {
        return null;
      }
    }
    return params;
  }
  function findMatchingRoute(routes, req) {
    const method = req.method.toUpperCase();
    for (const route of routes) {
      const rMethod = route.method.toUpperCase();
      if (rMethod === "CRUD") {
        const base = route.path.replace(/\/$/, "") || "/";
        const colParams = matchPath(base, req.path);
        if (colParams !== null && (method === "GET" || method === "POST")) {
          return { route, params: colParams, crudAction: method === "GET" ? "list" : "create" };
        }
        const itemParams = matchPath(`${base}/{id}`, req.path);
        if (itemParams !== null && (method === "GET" || method === "PUT" || method === "PATCH" || method === "DELETE")) {
          return { route, params: itemParams, crudAction: method.toLowerCase() };
        }
        continue;
      }
      if (rMethod !== method) continue;
      const params = matchPath(route.path, req.path);
      if (params !== null) {
        return { route, params };
      }
    }
    return null;
  }
  function executeRoute(route, pathParams, req, schemas, fileStore, memoryStore, auth = anonymousAuth()) {
    const ctx2 = createRequestContext(req, pathParams, schemas, fileStore, memoryStore, auth);
    executeSteps(route.run, ctx2);
    return ctx2.response ?? { status: 200, body: null, auth, logs: ctx2.logs };
  }
  function executeCrudRoute(route, action, params, req, memoryStore, auth) {
    const key2 = `__crud_${route.path}`;
    if (!Array.isArray(memoryStore[key2])) memoryStore[key2] = [];
    const items = memoryStore[key2];
    if (action === "list") {
      return { status: 200, body: items, auth, logs: [] };
    }
    if (action === "create") {
      let parsed = {};
      try {
        parsed = JSON.parse(req.body ?? "{}");
      } catch {
        parsed = {};
      }
      if (!parsed.id) parsed.id = String(items.length + 1);
      items.push(parsed);
      return { status: 201, body: parsed, auth, logs: [] };
    }
    const id = params.id;
    const idx = items.findIndex((item) => String(item.id) === String(id));
    if (action === "get") {
      return idx >= 0 ? { status: 200, body: items[idx], auth, logs: [] } : { status: 404, body: { error: "Not found", id }, auth, logs: [] };
    }
    if (action === "put" || action === "patch") {
      let parsed = {};
      try {
        parsed = JSON.parse(req.body ?? "{}");
      } catch {
        parsed = {};
      }
      if (idx < 0) return { status: 404, body: { error: "Not found", id }, auth, logs: [] };
      items[idx] = { ...items[idx], ...parsed, id };
      return { status: 200, body: items[idx], auth, logs: [] };
    }
    if (action === "delete") {
      if (idx < 0) return { status: 404, body: { error: "Not found", id }, auth, logs: [] };
      const [removed] = items.splice(idx, 1);
      return { status: 200, body: { deleted: true, item: removed }, auth, logs: [] };
    }
    return { status: 405, body: { error: "Method not allowed" }, auth, logs: [] };
  }
  function handleRequest(state, req) {
    const app = state.app ?? null;
    const authSchemes = state.authSchemes ?? {};
    const corsHeaders = buildCorsHeaders(app, req);
    const tokenResp = tryHandleTokenEndpoint(authSchemes, req);
    if (tokenResp) {
      tokenResp.headers = { ...corsHeaders, ...tokenResp.headers ?? {} };
      return tokenResp;
    }
    const match = findMatchingRoute(state.routes, req);
    if (!match) {
      return {
        status: 404,
        headers: { ...corsHeaders, "Content-Type": "text/plain; charset=utf-8" },
        body: `Route not found: ${req.method.toUpperCase()} ${req.path}`,
        auth: anonymousAuth(),
        logs: []
      };
    }
    const authResult = enforceRouteAuth(match.route, app, authSchemes, req);
    if (!authResult.ok) {
      authResult.response.headers = { ...corsHeaders, ...authResult.response.headers ?? {} };
      return authResult.response;
    }
    const auth = authResult.auth;
    const rlHeaders = {};
    const rlPolicy = resolveRateLimitPolicy(match.route, app);
    if (rlPolicy && state.rateLimiter) {
      const bucketScope = match.route.meta.rate_limit !== void 0 ? `${match.route.method.toUpperCase()} ${match.route.path}` : "__app__";
      const rlCheck = state.rateLimiter.check(bucketScope, rlPolicy, req, auth);
      Object.assign(rlHeaders, rlCheck.headers);
      if (!rlCheck.allowed) {
        return {
          status: 429,
          headers: { ...corsHeaders, ...rlHeaders, "Content-Type": "application/json" },
          body: {
            error: "Too Many Requests",
            limit: rlPolicy.requests,
            window: rlPolicy.window,
            retry_after: Number(rlHeaders["Retry-After"] ?? rlPolicy.window)
          },
          auth,
          logs: []
        };
      }
    }
    const resp = match.crudAction ? executeCrudRoute(match.route, match.crudAction, match.params, req, state.memoryStore, auth) : executeRoute(
      match.route,
      match.params,
      req,
      state.schemas,
      state.fileStore,
      state.memoryStore,
      auth
    );
    const isJson = resp.body !== null && typeof resp.body === "object";
    resp.headers = {
      ...corsHeaders,
      ...rlHeaders,
      "Content-Type": isJson ? "application/json" : "text/plain; charset=utf-8",
      ...resp.headers ?? {}
    };
    resp.auth = auth;
    return resp;
  }

  // ../rune-emulator/src/engine/graphql_lite.ts
  function stripComments(src) {
    return src.replace(/#[^\n]*/g, "");
  }
  function skipWs(src, i) {
    while (i < src.length && /[\s,]/.test(src[i])) i++;
    return i;
  }
  function readIdent(src, i) {
    const start = i;
    while (i < src.length && /[A-Za-z0-9_]/.test(src[i])) i++;
    return [src.slice(start, i), i];
  }
  function readValue(src, i, vars) {
    i = skipWs(src, i);
    if (i >= src.length) return [null, i];
    const ch = src[i];
    if (ch === "$") {
      const [vname, next3] = readIdent(src, i + 1);
      return [vars[vname], next3];
    }
    if (ch === '"') {
      let out = "";
      i++;
      while (i < src.length && src[i] !== '"') {
        if (src[i] === "\\" && i + 1 < src.length) {
          const esc = src[i + 1];
          out += esc === "n" ? "\n" : esc === "t" ? "	" : esc;
          i += 2;
        } else {
          out += src[i++];
        }
      }
      if (src[i] === '"') i++;
      return [out, i];
    }
    if (ch === "[") {
      const arr = [];
      i++;
      while (i < src.length) {
        i = skipWs(src, i);
        if (src[i] === "]") {
          i++;
          break;
        }
        const [val, next3] = readValue(src, i, vars);
        arr.push(val);
        i = next3;
      }
      return [arr, i];
    }
    if (ch === "{") {
      const obj = {};
      i++;
      while (i < src.length) {
        i = skipWs(src, i);
        if (src[i] === "}") {
          i++;
          break;
        }
        const [k, afterK] = readIdent(src, i);
        i = skipWs(src, afterK);
        if (src[i] === ":") i++;
        const [val, next3] = readValue(src, i, vars);
        if (k) obj[k] = val;
        i = next3;
      }
      return [obj, i];
    }
    const numMatch = src.slice(i).match(/^-?(?:0|[1-9]\d*)(?:\.\d+)?/);
    if (numMatch) return [Number(numMatch[0]), i + numMatch[0].length];
    const [word, next2] = readIdent(src, i);
    if (word === "true") return [true, next2];
    if (word === "false") return [false, next2];
    if (word === "null") return [null, next2];
    return [word, next2];
  }
  function readSelectionFields(src, i) {
    const fields2 = [];
    if (src[i] !== "{") return [fields2, i];
    i++;
    while (i < src.length) {
      i = skipWs(src, i);
      if (i >= src.length || src[i] === "}") {
        i++;
        break;
      }
      const [name2, afterName] = readIdent(src, i);
      if (!name2) {
        i++;
        continue;
      }
      i = skipWs(src, afterName);
      if (src[i] === ":") {
        const [realName, afterReal] = readIdent(src, skipWs(src, i + 1));
        if (realName) fields2.push(realName);
        i = skipWs(src, afterReal);
      } else {
        fields2.push(name2);
      }
      if (src[i] === "{") {
        let depth = 1;
        i++;
        while (i < src.length && depth > 0) {
          if (src[i] === "{") depth++;
          else if (src[i] === "}") depth--;
          i++;
        }
      }
    }
    return [fields2, i];
  }
  function parseGraphqlOperation(source, variables) {
    const src = stripComments(source).trim();
    let i = skipWs(src, 0);
    let kind = "query";
    if (src.slice(i).startsWith("mutation")) {
      kind = "mutation";
      i += "mutation".length;
    } else if (src.slice(i).startsWith("query")) {
      kind = "query";
      i += "query".length;
    }
    const openBrace = src.indexOf("{", i);
    if (openBrace < 0) {
      throw new Error('GraphQL query must contain a selection set "{ ... }".');
    }
    i = openBrace + 1;
    const calls = [];
    while (i < src.length) {
      i = skipWs(src, i);
      if (i >= src.length || src[i] === "}") break;
      const [first, afterFirst] = readIdent(src, i);
      if (!first) {
        i++;
        continue;
      }
      let alias = first;
      let name2 = first;
      i = skipWs(src, afterFirst);
      if (src[i] === ":") {
        const [actual, afterActual] = readIdent(src, skipWs(src, i + 1));
        name2 = actual || first;
        i = skipWs(src, afterActual);
      }
      const args = {};
      if (src[i] === "(") {
        i++;
        while (i < src.length) {
          i = skipWs(src, i);
          if (src[i] === ")") {
            i++;
            break;
          }
          const [argName, afterArg] = readIdent(src, i);
          i = skipWs(src, afterArg);
          if (src[i] === ":") i++;
          const [argVal, afterVal] = readValue(src, i, variables);
          if (argName) args[argName] = argVal;
          i = afterVal;
        }
      }
      i = skipWs(src, i);
      let selection = [];
      if (src[i] === "{") {
        const [sel, afterSel] = readSelectionFields(src, i);
        selection = sel;
        i = afterSel;
      }
      calls.push({ alias, name: name2, args, selection });
    }
    if (calls.length === 0) {
      throw new Error("GraphQL selection set is empty.");
    }
    return { kind, calls };
  }
  function projectValue(val, selection) {
    if (val == null || selection.length === 0) return val;
    if (Array.isArray(val)) return val.map((item) => projectValue(item, selection));
    if (typeof val === "object") {
      const rec = val;
      const out = {};
      for (const key2 of selection) {
        if (key2 === "__typename") out.__typename = "Object";
        else if (key2 in rec) out[key2] = rec[key2];
        else out[key2] = null;
      }
      return out;
    }
    return val;
  }
  function checkFieldAuth(field2, auth) {
    const reqRoles = field2.roles ?? [];
    const reqScopes = field2.scopes ?? [];
    if (reqRoles.length === 0 && reqScopes.length === 0) return null;
    if (!auth.authenticated) return "Unauthorized";
    if (reqRoles.length > 0 && !reqRoles.some((r) => auth.roles.includes(r))) {
      return `Forbidden: missing required role (${reqRoles.join(" or ")})`;
    }
    if (reqScopes.length > 0) {
      const missing = reqScopes.filter((s) => !auth.scopes.includes(s));
      if (missing.length > 0) {
        return `Forbidden: missing required scope(s): ${missing.join(", ")}`;
      }
    }
    return null;
  }
  function executeGraphqlLite(doc, fileStore, memoryStore, auth = anonymousAuth(), payload) {
    if (!payload || typeof payload.query !== "string" || !payload.query.trim()) {
      return {
        status: 400,
        headers: { "Content-Type": "application/json" },
        body: { errors: [{ message: 'GraphQL request requires a non-empty "query" string.' }] },
        auth,
        logs: []
      };
    }
    const variables = payload.variables && typeof payload.variables === "object" && !Array.isArray(payload.variables) ? payload.variables : {};
    let parsed;
    try {
      parsed = parseGraphqlOperation(payload.query, variables);
    } catch (err) {
      return {
        status: 400,
        headers: { "Content-Type": "application/json" },
        body: { errors: [{ message: err instanceof Error ? err.message : String(err) }] },
        auth,
        logs: []
      };
    }
    const data = {};
    const errors = [];
    const logs = [];
    for (const call of parsed.calls) {
      if (parsed.kind === "query" && call.name === "health") {
        data[call.alias] = "OK";
        continue;
      }
      const field2 = doc.graphql.fields.find((f) => f.kind === parsed.kind && f.name === call.name);
      if (!field2) {
        data[call.alias] = null;
        errors.push({
          message: `Unknown GraphQL ${parsed.kind} field "${call.name}"`,
          path: [call.alias]
        });
        continue;
      }
      const authErr = checkFieldAuth(field2, auth);
      if (authErr) {
        data[call.alias] = null;
        errors.push({ message: authErr, path: [call.alias] });
        continue;
      }
      const reqCtx = createRequestContext(
        { method: "GRAPHQL", path: "/graphql" },
        {},
        doc.schemas,
        fileStore,
        memoryStore,
        auth
      );
      Object.assign(reqCtx.state, call.args);
      try {
        executeSteps(field2.run, reqCtx);
        logs.push(...reqCtx.logs);
        if (reqCtx.response && reqCtx.response.status >= 400) {
          data[call.alias] = null;
          const msg = typeof reqCtx.response.body === "string" ? reqCtx.response.body : JSON.stringify(reqCtx.response.body);
          errors.push({ message: msg, path: [call.alias] });
        } else {
          data[call.alias] = projectValue(reqCtx.response?.body ?? null, call.selection);
        }
      } catch (err) {
        data[call.alias] = null;
        errors.push({
          message: err instanceof Error ? err.message : String(err),
          path: [call.alias]
        });
      }
    }
    const body = { data };
    if (errors.length > 0) body.errors = errors;
    return {
      status: 200,
      headers: { "Content-Type": "application/json" },
      body,
      auth,
      logs
    };
  }

  // ../rune-emulator/src/rest.ts
  function createRestApp(doc, seed = {}) {
    const fileStore = Object.assign({}, seed.files ?? {});
    const memoryStore = {};
    for (const [name2, value] of Object.entries(doc.rawSections)) {
      if (name2.startsWith("Memory/")) {
        memoryStore[name2.slice("Memory/".length)] = JSON.parse(JSON.stringify(value.record ?? value));
      } else if (name2 === "Memory") {
        Object.assign(memoryStore, JSON.parse(JSON.stringify(value)));
      }
    }
    Object.assign(memoryStore, seed.memory ?? {});
    const rateLimiter = new EmulatorRateLimiter();
    if (doc.app && doc.app.run.length > 0) {
      const mockReq = { method: "INTERNAL", path: "/_init" };
      const ctx2 = createRequestContext(mockReq, {}, doc.schemas, fileStore, memoryStore);
      executeSteps(doc.app.run, ctx2);
    }
    return {
      document: doc,
      fileStore,
      memoryStore,
      resetRateLimits() {
        rateLimiter.reset();
      },
      request(req) {
        const cleanPath = req.path.split("?")[0].replace(/\/$/, "") || "/";
        if (doc.graphql.fields.length > 0 && req.method.toUpperCase() === "POST" && cleanPath === "/graphql") {
          const corsHeaders = buildCorsHeaders(doc.app, req);
          const syntheticRoute = { method: "POST", path: "/graphql", run: [], meta: {} };
          const authRes = enforceRouteAuth(syntheticRoute, doc.app, doc.authSchemes, req);
          if (!authRes.ok) {
            authRes.response.headers = { ...corsHeaders, ...authRes.response.headers ?? {} };
            return authRes.response;
          }
          const rlHeaders = {};
          const rlPolicy = resolveRateLimitPolicy(syntheticRoute, doc.app);
          if (rlPolicy) {
            const rlCheck = rateLimiter.check("__app__", rlPolicy, req, authRes.auth);
            Object.assign(rlHeaders, rlCheck.headers);
            if (!rlCheck.allowed) {
              return {
                status: 429,
                headers: { ...corsHeaders, ...rlHeaders, "Content-Type": "application/json" },
                body: {
                  error: "Too Many Requests",
                  limit: rlPolicy.requests,
                  window: rlPolicy.window,
                  retry_after: Number(rlHeaders["Retry-After"] ?? rlPolicy.window)
                },
                auth: authRes.auth,
                logs: []
              };
            }
          }
          let payload = {};
          try {
            payload = JSON.parse(req.body ?? "{}");
          } catch {
            return {
              status: 400,
              headers: { ...corsHeaders, ...rlHeaders, "Content-Type": "application/json" },
              body: { errors: [{ message: "GraphQL request body must be valid JSON." }] },
              auth: authRes.auth,
              logs: []
            };
          }
          const resp = executeGraphqlLite(doc, fileStore, memoryStore, authRes.auth, payload);
          resp.headers = { ...corsHeaders, ...rlHeaders, ...resp.headers ?? {} };
          return resp;
        }
        const tokenResp = tryHandleTokenEndpoint(doc.authSchemes, req);
        if (tokenResp) {
          tokenResp.headers = { ...buildCorsHeaders(doc.app, req), ...tokenResp.headers ?? {} };
          return tokenResp;
        }
        return handleRequest(
          {
            app: doc.app,
            routes: doc.routes,
            schemas: doc.schemas,
            authSchemes: doc.authSchemes,
            rateLimiter,
            fileStore,
            memoryStore
          },
          req
        );
      }
    };
  }

  // src/emulator.ts
  var cachedSource = "";
  var cachedApp = null;
  function getOrBuildApp(source) {
    if (cachedApp && cachedSource === source) {
      return cachedApp;
    }
    const doc = parseSections(source);
    cachedApp = createRestApp(doc);
    cachedSource = source;
    return cachedApp;
  }
  function resetRuneEmulator() {
    if (cachedApp) {
      cachedApp.resetRateLimits();
    }
    cachedSource = "";
    cachedApp = null;
    return true;
  }
  function utf8(s) {
    if (typeof TextEncoder !== "undefined") return new TextEncoder().encode(s);
    const out = [];
    for (let i = 0; i < s.length; i++) out.push(s.charCodeAt(i) & 255);
    return new Uint8Array(out);
  }
  function encodeBase64String(s) {
    return bytesToBase64(utf8(String(s ?? "")));
  }
  function mintJwtForScheme(app, schemeName, username, password) {
    const scheme = app.document.authSchemes[schemeName];
    if (!scheme) return null;
    const ep = String(scheme.kv.token_endpoint ?? "").trim().replace(/^["']|["']$/g, "");
    if (ep) {
      const res = app.request({
        method: "POST",
        path: ep,
        body: JSON.stringify({ username, password })
      });
      if (res.status === 200 && res.body && typeof res.body === "object" && "token" in res.body) {
        return String(res.body.token);
      }
      return null;
    }
    const matched = scheme.users.find(
      (u) => String(u.username ?? "") === username && String(u.password ?? "") === password
    );
    if (!matched) return null;
    const nowSec = Math.floor(Date.now() / 1e3);
    const expSec = Number(scheme.kv.expiration ?? 3600) || 3600;
    const roles = parseStringList(matched.roles);
    const scopes = parseStringList(matched.scopes);
    const payload = {
      sub: username,
      iat: nowSec,
      exp: nowSec + expSec,
      roles,
      scope: scopes.join(" "),
      scopes
    };
    const iss = String(scheme.kv.issuer ?? "").trim().replace(/^["']|["']$/g, "");
    const aud = String(scheme.kv.audience ?? "").trim().replace(/^["']|["']$/g, "");
    if (iss) payload.iss = iss;
    if (aud) payload.aud = aud;
    const secret = String(scheme.kv.secret ?? "vectrune-emulator-secret").trim().replace(/^["']|["']$/g, "");
    return signHs256Jwt(payload, secret);
  }
  function emulateRuneRequest(source, reqObj) {
    const src = String(source ?? "");
    const rawReq = reqObj && typeof reqObj === "object" ? reqObj : {};
    try {
      const app = getOrBuildApp(src);
      const headers = {};
      if (rawReq.headers && typeof rawReq.headers === "object") {
        for (const [k, v] of Object.entries(rawReq.headers)) {
          if (v != null) headers[k] = String(v);
        }
      }
      if (rawReq.jwt_login && typeof rawReq.jwt_login === "object") {
        const login = rawReq.jwt_login;
        const tok = mintJwtForScheme(
          app,
          String(login.scheme ?? ""),
          String(login.username ?? ""),
          String(login.password ?? "")
        );
        headers["Authorization"] = tok ? `Bearer ${tok}` : "Bearer invalid.jwt.credentials";
      }
      const res = app.request({
        method: String(rawReq.method ?? "GET"),
        path: String(rawReq.path ?? "/"),
        body: rawReq.body != null ? String(rawReq.body) : void 0,
        headers,
        clientIp: rawReq.client_ip != null ? String(rawReq.client_ip) : void 0
      });
      const respHeaders = res.headers ?? {};
      const headerLines = Object.entries(respHeaders).map(([k, v]) => `${k}: ${v}`);
      const isJson = res.body !== null && typeof res.body === "object";
      const bodyText = res.body === null || res.body === void 0 ? "" : isJson ? JSON.stringify(res.body, null, 2) : String(res.body);
      return {
        status: res.status,
        headers: respHeaders,
        header_lines: headerLines,
        body: res.body,
        body_text: bodyText,
        is_json: isJson,
        auth: res.auth ?? {
          authenticated: false,
          scheme: "",
          type: "anonymous",
          sub: "",
          roles: [],
          scopes: [],
          claims: {}
        },
        logs: res.logs ?? []
      };
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      return {
        status: 500,
        headers: { "Content-Type": "application/json" },
        header_lines: ["Content-Type: application/json"],
        body: { error: msg },
        body_text: JSON.stringify({ error: msg }, null, 2),
        is_json: true,
        auth: {
          authenticated: false,
          scheme: "",
          type: "anonymous",
          sub: "",
          roles: [],
          scopes: [],
          claims: {}
        },
        logs: []
      };
    }
  }
  coreFunctions["rune.emulate"] = emulateRuneRequest;
  coreFunctions["rune.emulate_reset"] = resetRuneEmulator;
  coreFunctions["rune.hmac_sha256"] = (secret, body, enc) => hmacSha256Encoded(String(secret ?? ""), String(body ?? ""), String(enc ?? "hex"));
  coreFunctions["rune.base64"] = encodeBase64String;

  // src/random.ts
  function seededRandom(seed) {
    if (!Number.isFinite(seed)) throw new Error("Random seed must be finite");
    let n = Math.trunc(seed) + 1831565813 | 0;
    n = Math.imul(n ^ n >>> 15, n | 1);
    n ^= n + Math.imul(n ^ n >>> 7, n | 61);
    return ((n ^ n >>> 14) >>> 0) / 4294967296;
  }
  function randomInt(min, max, seed) {
    min = Math.ceil(min);
    max = Math.floor(max);
    if (!Number.isSafeInteger(min) || !Number.isSafeInteger(max) || max < min) throw new Error("Invalid random integer range");
    return min + Math.floor((seed === void 0 ? Math.random() : seededRandom(seed)) * (max - min + 1));
  }
  function shuffled(values, seed) {
    const result = values.slice();
    for (let i = result.length - 1; i > 0; i--) {
      const j = randomInt(0, i, seed + i);
      [result[i], result[j]] = [result[j], result[i]];
    }
    return result;
  }

  // src/globals.ts
  function getWindowProp(key2) {
    return window[key2];
  }

  // src/utils.ts
  function hostingPrefix() {
    if (typeof document === "undefined") return "";
    return (document.querySelector('meta[name="rune-base-path"]')?.getAttribute("content") || "").replace(/\/$/, "");
  }
  function hostedUrl(value) {
    const prefix = hostingPrefix();
    if (!prefix || !value.startsWith("/") || value.startsWith("//") || value === prefix || value.startsWith(prefix + "/")) return value;
    return prefix + value;
  }
  var operatorCache = /* @__PURE__ */ new Map();
  function includesTopLevel2(input, delimiter) {
    const key2 = delimiter + "\0" + input;
    if (operatorCache.has(key2)) return operatorCache.get(key2);
    const result = scanTopLevel(input, delimiter);
    if (input.length <= 2048) {
      if (operatorCache.size >= 8192) operatorCache.delete(operatorCache.keys().next().value);
      operatorCache.set(key2, result);
    }
    return result;
  }
  function scanTopLevel(input, delimiter) {
    let depth = 0;
    let inQuotes = false;
    let quoteChar = "";
    for (let i = 0; i < input.length; i += 1) {
      const ch = input[i];
      if ((ch === '"' || ch === "'") && input[i - 1] !== "\\") {
        if (inQuotes && ch === quoteChar) {
          inQuotes = false;
          quoteChar = "";
        } else if (!inQuotes) {
          inQuotes = true;
          quoteChar = ch;
        }
        continue;
      }
      if (!inQuotes) {
        if (ch === "(" || ch === "[" || ch === "{") depth += 1;
        if (ch === ")" || ch === "]" || ch === "}") depth -= 1;
        if (depth === 0 && input.slice(i, i + delimiter.length) === delimiter) return true;
      }
    }
    return false;
  }
  function splitTopLevel2(input, delimiter) {
    const parts = [];
    let current = "";
    let depth = 0;
    let inQuotes = false;
    let quoteChar = "";
    for (let i = 0; i < input.length; i += 1) {
      const ch = input[i];
      if ((ch === '"' || ch === "'") && input[i - 1] !== "\\") {
        if (inQuotes && ch === quoteChar) {
          inQuotes = false;
          quoteChar = "";
        } else if (!inQuotes) {
          inQuotes = true;
          quoteChar = ch;
        }
        current += ch;
        continue;
      }
      if (!inQuotes) {
        if (ch === "[" || ch === "{" || ch === "(") depth += 1;
        if (ch === "]" || ch === "}" || ch === ")") depth -= 1;
        if (depth === 0 && input.slice(i, i + delimiter.length) === delimiter) {
          parts.push(current.trim());
          current = "";
          i += delimiter.length - 1;
          continue;
        }
      }
      current += ch;
    }
    if (current.trim().length > 0) {
      parts.push(current.trim());
    }
    return parts;
  }
  function normalizeLiteral2(value) {
    const trimmed = String(value || "").trim();
    if (trimmed.length >= 2 && (trimmed.startsWith('"') && trimmed.endsWith('"') || trimmed.startsWith("'") && trimmed.endsWith("'"))) {
      return trimmed.slice(1, -1);
    }
    return trimmed;
  }
  function valueToString2(value) {
    if (value === null || value === void 0) return "";
    if (typeof value === "string") return value;
    if (typeof value === "number" || typeof value === "boolean") return String(value);
    try {
      return JSON.stringify(value);
    } catch (_err) {
      return "";
    }
  }
  function decodeEscapes(value) {
    const OPEN = "\uE000";
    const CLOSE = "\uE001";
    const input = String(value || "");
    let output = "";
    for (let i = 0; i < input.length; i += 1) {
      const ch = input[i];
      if (ch === "\\" && i + 1 < input.length) {
        i += 1;
        const next2 = input[i];
        if (next2 === "n") output += "\n";
        else if (next2 === "r") output += "\r";
        else if (next2 === "t") output += "	";
        else if (next2 === '"') output += '"';
        else if (next2 === "'") output += "'";
        else if (next2 === "\\") output += "\\";
        else if (next2 === "{") output += OPEN;
        else if (next2 === "}") output += CLOSE;
        else output += next2;
        continue;
      }
      output += ch;
    }
    return output;
  }
  function expandPercentI18n(value) {
    const input = String(value || "");
    let output = "";
    for (let i = 0; i < input.length; i += 1) {
      const ch = input[i];
      if (ch !== "%") {
        output += ch;
        continue;
      }
      let inner = "";
      let closed = false;
      for (i += 1; i < input.length; i += 1) {
        if (input[i] === "%") {
          closed = true;
          break;
        }
        inner += input[i];
      }
      if (closed && inner.startsWith("i18n.")) {
        output += `{${inner}}`;
      } else {
        output += `%${inner}`;
        if (closed) output += "%";
      }
    }
    return output;
  }

  // src/interpolation.ts
  function interpolate(template, scope, nested = false) {
    const OPEN = "\uE000";
    const CLOSE = "\uE001";
    return expandPercentI18n(decodeEscapes(String(template || ""))).replace(/\{([^}]+)\}/g, function(match, expr) {
      const path = expr.trim();
      if (nested && (/^["']/.test(path) || path.includes(":") && !path.includes("?") || path.includes("\n"))) {
        return match;
      }
      const i18nValue = /^i18n(?:\.[A-Za-z0-9_$-]+)+$/.test(path) ? resolvePath2(path, scope) : void 0;
      if (nested && i18nValue === void 0 && /^[A-Za-z_$][\w$.[\]-]*$/.test(path) && resolvePath2(path, scope) === void 0) {
        return match;
      }
      const resolved = valueToString2(i18nValue === void 0 ? evaluateExpression2(expr, scope) : i18nValue);
      return resolved.includes("{") && resolved.includes("}") ? interpolate(resolved, scope, true) : resolved;
    }).replace(new RegExp(OPEN, "g"), "{").replace(new RegExp(CLOSE, "g"), "}");
  }

  // src/modular.ts
  function callableName(name2, kind) {
    const c = ctx();
    if (!c.logicOwner) return name2;
    const definitions2 = kind === "action" ? c.actionDefinitions : c.helperDefinitions;
    const qualified = `${c.logicOwner.replace(/^@/, "")}.${name2}`;
    return Object.prototype.hasOwnProperty.call(definitions2, qualified) ? qualified : name2;
  }
  function inLogicScope(name2, definition, receiver, run) {
    const c = ctx(), owner = definition.scope;
    if (c.logicOwner && !owner) throw new Error(`Scoped logic cannot call unscoped member: ${name2}`);
    if (definition.private && c.logicOwner !== owner) throw new Error(`Private Rune-Web member: ${name2}`);
    if (!owner && !c.logicState) return run();
    const scoped = !owner ? { ...c, logicState: void 0, logicOwner: void 0 } : (() => {
      const state = owner.startsWith("@") ? receiver : c.app.state[owner];
      if (!state || typeof state !== "object" || Array.isArray(state)) {
        throw new Error(`Rune-Web ${name2} requires ${owner.startsWith("@") ? "an entity receiver" : "module state"}`);
      }
      return { ...c, logicState: state, logicOwner: owner };
    })();
    try {
      return withContext(scoped, run);
    } finally {
      if ((scoped.stateVersion || 0) > (c.stateVersion || 0)) c.stateVersion = scoped.stateVersion;
      if (scoped.watcherSnapshots && !c.watcherSnapshots) c.watcherSnapshots = scoped.watcherSnapshots;
    }
  }
  var moduleNames = /* @__PURE__ */ new WeakMap();
  var readonlyValues = /* @__PURE__ */ new WeakMap();
  function readonlyModuleValue(value, owner) {
    if (!value || typeof value !== "object") return value;
    let owners = readonlyValues.get(value);
    if (!owners) {
      owners = /* @__PURE__ */ new Map();
      readonlyValues.set(value, owners);
    }
    let wrapped = owners.get(owner);
    if (!wrapped) {
      const app = ctx().app;
      const guard = () => {
        const context = currentContext();
        if (context?.app !== app || context.logicOwner !== owner) throw new Error("Module state is read-only outside its actions");
      };
      wrapped = new Proxy(value, {
        get: (target, key2) => readonlyModuleValue(Reflect.get(target, key2), owner),
        set: (target, key2, next2) => {
          guard();
          return Reflect.set(target, key2, next2);
        },
        deleteProperty: (target, key2) => {
          guard();
          return Reflect.deleteProperty(target, key2);
        },
        defineProperty: (target, key2, property) => {
          guard();
          return Reflect.defineProperty(target, key2, property);
        },
        setPrototypeOf: (target, prototype) => {
          guard();
          return Reflect.setPrototypeOf(target, prototype);
        }
      });
      owners.set(owner, wrapped);
    }
    return wrapped;
  }
  function moduleStateNames() {
    const c = ctx();
    let names = moduleNames.get(c.actionDefinitions);
    if (!names) {
      names = new Set([...Object.values(c.actionDefinitions), ...Object.values(c.helperDefinitions)].map((def) => def.scope).filter((owner) => Boolean(owner && !owner.startsWith("@"))));
      moduleNames.set(c.actionDefinitions, names);
    }
    return names;
  }
  function moduleState(name2) {
    return moduleStateNames().has(name2);
  }

  // src/scope.ts
  var pathSegmentsCache = /* @__PURE__ */ new Map();
  function splitPathSegments2(expr) {
    const raw = String(expr || "");
    const cached = pathSegmentsCache.get(raw);
    if (cached) return cached;
    const str = raw.indexOf("[]") >= 0 ? raw.replace(/\[\]([a-zA-Z_$][\w$]*)/g, "[].(it.$1 == $1)") : raw;
    const segments = [];
    let current = "";
    let bracketDepth = 0;
    let inBracketString = false;
    let escaped = false;
    let inParens = 0;
    for (let i = 0; i < str.length; i++) {
      const ch = str[i];
      if (bracketDepth > 0 && inBracketString) {
        current += ch;
        if (escaped) escaped = false;
        else if (ch === "\\") escaped = true;
        else if (ch === '"') inBracketString = false;
        continue;
      }
      if (bracketDepth > 0 && ch === '"') {
        inBracketString = true;
        current += ch;
        continue;
      }
      if (ch === "(") inParens++;
      if (ch === ")") inParens = Math.max(0, inParens - 1);
      if (inParens > 0 && !(ch === "(" && str.slice(i - 3, i + 1) === "[].(")) {
        if (bracketDepth > 0 && ch === "[") bracketDepth++;
        if (bracketDepth > 0 && ch === "]") bracketDepth--;
        current += ch;
        continue;
      }
      if (ch === "." && bracketDepth === 0) {
        if (current.trim()) segments.push(current.trim());
        current = "";
        continue;
      }
      if (ch === "[") {
        if (bracketDepth === 0 && str.slice(i, i + 4) === "[].(") {
          if (current.trim()) segments.push(current.trim());
          current = "[].(";
          i += 3;
          inParens++;
          continue;
        }
        if (bracketDepth === 0) {
          if (current.trim()) segments.push(current.trim());
          current = "[";
        } else {
          current += "[";
        }
        bracketDepth++;
        continue;
      }
      if (ch === "]") {
        if (bracketDepth > 0) {
          bracketDepth--;
          current += "]";
          if (bracketDepth === 0) {
            segments.push(current.trim());
            current = "";
          }
          continue;
        }
      }
      current += ch;
    }
    if (current.trim()) segments.push(current.trim());
    if (pathSegmentsCache.size >= 4096) pathSegmentsCache.clear();
    pathSegmentsCache.set(raw, segments);
    return segments;
  }
  var expressionNames = /* @__PURE__ */ new Map();
  var isolatedHelpers = /* @__PURE__ */ new WeakMap();
  function buildScope(locals, expression) {
    const c = ctx();
    if (c.logicState) return Object.assign({}, c.logicState, locals);
    let isolated = isolatedHelpers.get(c.helperDefinitions);
    if (isolated === void 0) {
      isolated = Object.values(c.helperDefinitions).every((def) => Boolean(def.scope || def.entity));
      isolatedHelpers.set(c.helperDefinitions, isolated);
    }
    if (c.compactScopes && expression !== void 0 && isolated) {
      let names = expressionNames.get(expression);
      if (!names) {
        const bindings = new Set(expression.match(/[A-Za-z_$][\w$]*/g) || []);
        names = [...bindings];
        if (bindings.has("with") || bindings.has("all")) {
          names = [.../* @__PURE__ */ new Set([...names, ...names.map((name2) => `${name2}_batch`)])];
        }
        if (expressionNames.size >= 4096) expressionNames.clear();
        expressionNames.set(expression, names);
      }
      const scope2 = {};
      const derived = c.app.derived;
      const state = c.app.state;
      const hasOwn = Object.prototype.propertyIsEnumerable;
      for (let i = 0; i < names.length; i++) {
        const name2 = names[i];
        if (name2 === "history" && c.history && !(locals && Object.prototype.hasOwnProperty.call(locals, "history"))) {
          scope2.history = c.history.view();
          continue;
        }
        if (locals && hasOwn.call(locals, name2)) {
          scope2[name2] = locals[name2];
        } else if (derived && hasOwn.call(derived, name2)) {
          scope2[name2] = derived[name2];
        } else if (state && hasOwn.call(state, name2)) {
          scope2[name2] = moduleState(name2) ? readonlyModuleValue(state[name2], name2) : state[name2];
        }
      }
      return scope2;
    }
    const historyBase = c.history ? { history: c.history.view() } : {};
    const scope = Object.assign(historyBase, c.app.state, c.app.derived, locals || {});
    for (const name2 of moduleStateNames()) {
      if (scope[name2] === c.app.state[name2]) scope[name2] = readonlyModuleValue(scope[name2], name2);
    }
    return scope;
  }

  // src/music_clock.ts
  var MusicClock = class {
    constructor(time, bpm, beat = 0) {
      this.marks = [{ time, bpm, beat }];
    }
    at(position, key2) {
      let i = this.marks.length - 1;
      while (i > 0 && this.marks[i][key2] > position) i--;
      return this.marks[i];
    }
    beatAt(time) {
      const mark = this.at(time, "time");
      return mark.beat + (time - mark.time) / (60 / mark.bpm);
    }
    timeAt(beat) {
      const mark = this.at(beat, "beat");
      return mark.time + (beat - mark.beat) * (60 / mark.bpm);
    }
    tempoAt(time) {
      return this.at(time, "time").bpm;
    }
    pendingTempoChanges(after) {
      return this.marks.filter((mark) => mark.time > after);
    }
    changeAfter(bpm, scheduledUntil) {
      while (this.marks.length > 1 && this.marks[this.marks.length - 1].time > scheduledUntil) {
        this.marks.pop();
      }
      if (this.tempoAt(scheduledUntil) === bpm) return;
      const beat = Math.max(Math.floor(this.beatAt(scheduledUntil)) + 1, this.marks[0].beat);
      const mark = { beat, time: this.timeAt(beat), bpm };
      this.marks.push(mark);
      return mark;
    }
  };
  function audioPresentationTime(audio) {
    const marker = audio.getOutputTimestamp?.();
    if (marker?.performanceTime && marker.contextTime !== void 0) {
      return Math.min(audio.currentTime, marker.contextTime + (performance.now() - marker.performanceTime) / 1e3);
    }
    return audio.currentTime - (audio.baseLatency || 0) - (audio.outputLatency || 0);
  }

  // src/audio_sync.ts
  var AudioSyncEngine = class {
    constructor() {
      this.scheduledNotes = [];
      this.listeners = /* @__PURE__ */ new Set();
      this.animFrameId = null;
      this.isPlaying = false;
      this.isPaused = false;
      this.activeTrackName = null;
      this.tempoBpm = 128;
      this.timeSignature = "4/4";
      this.totalBars = 4;
      this.totalBeats = 16;
      this.clock = new MusicClock(0, 128);
      this.parkedBeat = 0;
      this.syncPage = true;
      this.getAudioCtx = null;
      this.lastActiveStepId = -1;
      this.lastActiveBar = -1;
      this.channelStepIds = {};
    }
    /**
     * Configure the audio context provider and track metadata.
     */
    configure(options) {
      this.getAudioCtx = options.getAudioContext;
      this.syncPage = options.syncPage ?? true;
    }
    /**
     * Subscribe a callback to audio sync updates.
     */
    subscribe(listener) {
      this.listeners.add(listener);
      return () => {
        this.listeners.delete(listener);
      };
    }
    /**
     * Record a scheduled note with its precise Web Audio hardware timestamp.
     */
    enqueueNote(note) {
      this.scheduledNotes.push(note);
    }
    /**
     * Notify sync engine that playback has started or resumed.
     */
    onPlay(params) {
      this.isPlaying = true;
      this.isPaused = false;
      this.activeTrackName = params.track;
      this.tempoBpm = params.tempo;
      this.timeSignature = params.timeSignature;
      this.totalBars = params.totalBars;
      this.totalBeats = params.totalBeats;
      this.clock = params.clock ?? new MusicClock(params.startTime, params.tempo);
      this.parkedBeat = params.startBeat ?? 0;
      this.scheduledNotes = [];
      this.lastActiveStepId = -1;
      this.lastActiveBar = -1;
      this.channelStepIds = {};
      this.startLoop();
    }
    /**
     * Notify sync engine that playback has paused.
     */
    onPause(beat = this.getSnapshot().currentBeat) {
      this.tempoBpm = this.getSnapshot().tempo;
      this.parkedBeat = beat;
      this.isPaused = true;
      this.stopLoop();
      const snapshot = this.getSnapshot();
      this.updatePageState(snapshot.currentBeat, snapshot.currentBar, snapshot.progressPercent, snapshot.activeStepId);
      this.broadcastSnapshot();
    }
    /**
     * Notify sync engine that playback has stopped.
     */
    onStop() {
      this.isPlaying = false;
      this.isPaused = false;
      this.activeTrackName = null;
      this.parkedBeat = 0;
      this.scheduledNotes = [];
      this.channelStepIds = {};
      this.lastActiveStepId = -1;
      this.lastActiveBar = -1;
      this.stopLoop();
      this.clearVisuals();
      this.broadcastSnapshot();
    }
    /**
     * Get current snapshot of the audio sync state.
     */
    getSnapshot() {
      const ctx2 = this.getAudioCtx ? this.getAudioCtx() : null;
      const visualTime = ctx2 ? Math.max(0, audioPresentationTime(ctx2)) : 0;
      const beat = this.isPlaying && !this.isPaused && this.totalBeats > 0 ? Math.max(this.parkedBeat, this.clock.beatAt(visualTime)) % this.totalBeats : this.parkedBeat;
      const beatsPerBar = this.timeSignature.startsWith("3/") ? 3 : 4;
      const currentBeat = beat;
      const currentBar = Math.min(this.totalBars, Math.floor(currentBeat / beatsPerBar) + 1);
      const progressPercent = this.totalBeats > 0 ? currentBeat / this.totalBeats * 100 : 0;
      return {
        isPlaying: this.isPlaying,
        isPaused: this.isPaused,
        track: this.activeTrackName,
        tempo: this.isPlaying && !this.isPaused ? this.clock.tempoAt(visualTime) : this.tempoBpm,
        timeSignature: this.timeSignature,
        currentBeat,
        currentBar,
        totalBars: this.totalBars,
        totalBeats: this.totalBeats,
        progressPercent,
        activeStepId: this.lastActiveStepId,
        activeBar: currentBar,
        channelStepIds: { ...this.channelStepIds }
      };
    }
    startLoop() {
      if (typeof window === "undefined") return;
      if (this.animFrameId) {
        cancelAnimationFrame(this.animFrameId);
        this.animFrameId = null;
      }
      const tick = () => {
        if (!this.isPlaying || this.isPaused) {
          return;
        }
        this.updateFrame();
        this.animFrameId = requestAnimationFrame(tick);
      };
      this.animFrameId = requestAnimationFrame(tick);
    }
    stopLoop() {
      if (typeof window === "undefined") return;
      if (this.animFrameId) {
        cancelAnimationFrame(this.animFrameId);
        this.animFrameId = null;
      }
    }
    updateFrame() {
      const ctx2 = this.getAudioCtx ? this.getAudioCtx() : null;
      if (!ctx2) return;
      const visualTime = audioPresentationTime(ctx2);
      this.scheduledNotes = this.scheduledNotes.filter((n) => n.endTime >= visualTime - 0.5);
      const previous = this.channelStepIds;
      const sounding = /* @__PURE__ */ Object.create(null);
      for (const note of this.scheduledNotes) {
        if (visualTime >= note.startTime && visualTime < note.endTime) {
          sounding[note.channel] = note.stepId;
        }
      }
      this.channelStepIds = sounding;
      const currentStepId = sounding[this.getActiveVoice()] ?? -1;
      const channels2 = Object.keys(sounding);
      const changedSteps = currentStepId !== this.lastActiveStepId || channels2.length !== Object.keys(previous).length || channels2.some((channel) => sounding[channel] !== previous[channel]);
      const elapsedBeat = Math.max(this.parkedBeat, this.clock.beatAt(visualTime));
      const beatsPerBar = this.timeSignature.startsWith("3/") ? 3 : 4;
      const currentBeat = this.totalBeats > 0 ? elapsedBeat % this.totalBeats : elapsedBeat;
      const currentBar = Math.min(this.totalBars, Math.floor(currentBeat / beatsPerBar) + 1);
      const progressPercent = this.totalBeats > 0 ? currentBeat / this.totalBeats * 100 : 0;
      if (this.syncPage && typeof document !== "undefined" && document.documentElement) {
        const rootStyle = document.documentElement.style;
        rootStyle.setProperty("--music-beat", currentBeat.toFixed(3));
        rootStyle.setProperty("--music-bar", String(currentBar));
        rootStyle.setProperty("--music-progress", `${progressPercent.toFixed(2)}%`);
        rootStyle.setProperty("--music-seq-left", `${Math.round(currentBeat * 120)}px`);
        rootStyle.setProperty("--music-playing", this.isPlaying ? "1" : "0");
      }
      if (this.syncPage) this.updateDeclarativeDom(currentBeat, progressPercent, currentBar, currentStepId, changedSteps);
      if (changedSteps || currentBar !== this.lastActiveBar) {
        this.lastActiveStepId = currentStepId;
        this.lastActiveBar = currentBar;
        this.updatePageState(currentBeat, currentBar, progressPercent, currentStepId);
        this.broadcastSnapshot();
      }
    }
    updatePageState(beat, bar, progress, step) {
      if (!this.syncPage || typeof window === "undefined") return;
      try {
        const state = window?.__RuneWeb?.ctx?.()?.app?.state;
        if (state) {
          state.playback_step_id = step;
          state.playback_bar = bar;
          state.playback_beat = beat;
          state.playback_progress = progress;
          state.playback_playing = this.isPlaying && !this.isPaused;
        }
      } catch (_) {
      }
    }
    updateDeclarativeDom(currentBeat, progressPercent, currentBar, activeStepId, changedSteps) {
      if (typeof document === "undefined") return;
      const progressPlayheads = document.querySelectorAll(
        '[data-sync-playhead="progress"], #ruler-playhead:not([data-sync-playhead])'
      );
      progressPlayheads.forEach((el) => {
        el.style.left = `${Math.min(100, Math.max(0, progressPercent))}%`;
        el.style.display = "block";
      });
      document.querySelectorAll('[data-sync-slider="beat"][aria-disabled="true"]').forEach((el) => {
        el.setAttribute("aria-valuenow", String(Math.round(currentBeat * 100) / 100));
      });
      const beatPlayheads = document.querySelectorAll(
        '[data-sync-playhead="beat"], #seq-playhead:not([data-sync-playhead])'
      );
      const beatPosition = (el) => {
        const bar = Number(el.dataset.syncViewBar) || 0;
        if (bar && currentBar !== bar) return;
        const beatsPerBar = this.timeSignature.startsWith("3/") ? 3 : 4;
        const beat = bar ? currentBeat - (bar - 1) * beatsPerBar : currentBeat;
        return Math.round(beat * (Number(el.dataset.syncPixelsPerBeat) || 120));
      };
      beatPlayheads.forEach((el) => {
        const pxLeft = beatPosition(el.parentElement ?? el);
        el.style.display = pxLeft === void 0 ? "none" : "block";
        if (pxLeft !== void 0) el.style.left = `${pxLeft}px`;
      });
      const scrollContainers = document.querySelectorAll(
        '[data-sync-scroll="beat"], .matrix-timeline-scroll'
      );
      scrollContainers.forEach((container) => {
        const pxLeft = beatPosition(container);
        if (pxLeft === void 0) return;
        if (pxLeft > container.scrollLeft + container.clientWidth - 140) {
          container.scrollLeft = pxLeft - 60;
        } else if (pxLeft < container.scrollLeft) {
          container.scrollLeft = Math.max(0, pxLeft - 60);
        }
      });
      if (currentBar !== this.lastActiveBar) {
        document.querySelectorAll(".playing-bar, [data-sync-playing-bar]").forEach((el) => {
          el.classList.remove("playing-bar");
          el.removeAttribute("data-sync-playing-bar");
        });
        document.querySelectorAll(
          `[data-sync-bar="${currentBar}"], .ruler-bar-item[data-bar-num="${currentBar}"]`
        ).forEach((el) => {
          el.classList.add("playing-bar");
          el.setAttribute("data-sync-playing-bar", "true");
        });
      }
      if (changedSteps) {
        document.querySelectorAll(".playing-step-now, [data-sync-playing-step]").forEach((el) => {
          el.classList.remove("playing-step-now");
          el.removeAttribute("data-sync-playing-step");
        });
      }
      for (const id of new Set(Object.values(this.channelStepIds))) {
        document.querySelectorAll(`[data-sync-step="${id}"], [data-step-idx="${id}"]:not([data-sync-step])`).forEach((el) => {
          const channel = el.getAttribute("data-sync-channel");
          if ((channel === null ? activeStepId : this.channelStepIds[channel]) !== id) return;
          el.classList.add("playing-step-now");
          el.setAttribute("data-sync-playing-step", "true");
        });
      }
    }
    clearVisuals() {
      if (!this.syncPage || typeof document === "undefined") return;
      if (document.documentElement) {
        const rootStyle = document.documentElement.style;
        rootStyle.setProperty("--music-beat", "0");
        rootStyle.setProperty("--music-bar", "1");
        rootStyle.setProperty("--music-progress", "0%");
        rootStyle.setProperty("--music-seq-left", "0px");
        rootStyle.setProperty("--music-playing", "0");
      }
      document.querySelectorAll(".playing-bar, [data-sync-playing-bar]").forEach((el) => {
        el.classList.remove("playing-bar");
        el.removeAttribute("data-sync-playing-bar");
      });
      document.querySelectorAll(".playing-step-now, [data-sync-playing-step]").forEach((el) => {
        el.classList.remove("playing-step-now");
        el.removeAttribute("data-sync-playing-step");
      });
      const rulerPlayhead = document.getElementById("ruler-playhead");
      if (rulerPlayhead && rulerPlayhead.getAttribute("data-sync-playhead") !== "css") {
        rulerPlayhead.style.left = "0%";
      }
      const seqPlayhead = document.getElementById("seq-playhead");
      if (seqPlayhead && seqPlayhead.getAttribute("data-sync-playhead") !== "css") {
        seqPlayhead.style.left = "0px";
      }
      try {
        const appState = window?.__RuneWeb?.ctx?.()?.app?.state;
        if (appState) {
          appState.playback_step_id = -1;
          appState.playback_bar = 1;
          appState.playback_beat = 0;
          appState.playback_progress = 0;
          appState.playback_playing = false;
        }
      } catch (_) {
      }
    }
    broadcastSnapshot() {
      const snapshot = this.getSnapshot();
      for (const listener of this.listeners) {
        try {
          listener(snapshot);
        } catch (err) {
          console.error("[AudioSyncEngine] Listener error:", err);
        }
      }
      if (typeof window !== "undefined") {
        try {
          window.dispatchEvent(new CustomEvent("rune:music-sync", { detail: snapshot }));
        } catch (_) {
        }
      }
    }
    getActiveVoice() {
      if (!this.syncPage) return "lead";
      try {
        const voice = window?.__RuneWeb?.ctx?.()?.app?.state?.active_voice;
        return String(voice || "lead");
      } catch {
        return "lead";
      }
    }
  };
  var audioSync = new AudioSyncEngine();

  // src/filter_lfo.ts
  var filterLfoBeats = {
    "1/1": 4,
    "1/2": 2,
    "1/4": 1,
    "1/8": 0.5,
    "1/16": 0.25,
    "1/32": 0.125,
    "1/4T": 2 / 3,
    "1/8T": 1 / 3,
    "1/16T": 1 / 6,
    "1/4D": 1.5,
    "1/8D": 0.75
  };
  function filterLfoDivision(value) {
    return typeof value === "string" && Object.prototype.hasOwnProperty.call(filterLfoBeats, value);
  }
  function filterLfoRate(config, bpm) {
    if (filterLfoDivision(config.division)) return bpm / (60 * filterLfoBeats[config.division]);
    return Math.max(0.05, Math.min(20, config.rate ?? 1));
  }
  function validateFilterLfo(config) {
    if (!config || typeof config !== "object" || Array.isArray(config) || Object.keys(config).some((key2) => !["rate", "division", "depth", "wave"].includes(key2)))
      throw new Error("Invalid filter LFO");
    if (config.division !== void 0) {
      if (!filterLfoDivision(config.division)) throw new Error("Unknown filter LFO division");
      if (config.rate !== void 0) throw new Error("Filter LFO uses either rate or division");
    }
    if (config.rate !== void 0 && (!Number.isFinite(config.rate) || config.rate < 0.05 || config.rate > 20))
      throw new Error("Filter LFO rate must be 0.05\u201320 Hz");
    if (config.depth !== void 0 && (!Number.isFinite(config.depth) || config.depth < 0 || config.depth > 4))
      throw new Error("Filter LFO depth must be 0\u20134 octaves");
    if (config.wave !== void 0 && !["sine", "triangle", "square", "sawtooth"].includes(config.wave))
      throw new Error("Unknown filter LFO waveform");
  }

  // src/music_arrangement.ts
  function compileMusicArrangement(def, parse) {
    if (!Object.keys(def.sections ?? {}).length && !def.arrangement?.length) return null;
    const parts = def.sections ?? {}, form = def.arrangement ?? [];
    if (!Object.keys(parts).length || Object.keys(parts).length > 32 || !form.length || form.length > 128)
      throw new Error("Music needs 1-32 sections and 1-128 arrangement entries");
    if (def.lead || def.bass || def.drums || Object.keys(def.tracks ?? {}).length || def.bars != null)
      throw new Error("Arranged music declares bars and note tracks inside sections");
    if (!["4/4", "3/4"].includes(def.time_signature ?? "4/4")) throw new Error("Arranged music supports 4/4 or 3/4 time");
    const beatsPerBar = def.time_signature === "3/4" ? 3 : 4;
    const channels2 = /* @__PURE__ */ new Set();
    const parsed = /* @__PURE__ */ Object.create(null);
    for (const [name2, part] of Object.entries(parts)) {
      const tracks = Object.entries(part).filter(([key2]) => key2 !== "bars");
      const authoredTracks = tracks.filter(([channel]) => !channel.startsWith("percussion/"));
      if (!name2 || !Number.isInteger(part.bars) || part.bars < 1 || part.bars > 64 || !tracks.length || authoredTracks.length > 16)
        throw new Error(`Music section ${name2} needs 1-64 integer bars and 1-16 tracks`);
      parsed[name2] = /* @__PURE__ */ Object.create(null);
      for (const [channel, notes] of tracks) {
        if (typeof notes !== "string") throw new Error(`Music section ${name2}/${channel} needs note text`);
        const events = parse(notes);
        const duration = events.reduce((sum, e) => sum + e.beats, 0);
        if (!Number.isFinite(duration) || duration > part.bars * beatsPerBar + 1e-8)
          throw new Error(`Music section ${name2}/${channel} exceeds its declared bars`);
        parsed[name2][channel] = events;
        channels2.add(channel);
      }
    }
    const result = { bars: 0, tracks: /* @__PURE__ */ Object.create(null), sections: [] };
    for (const channel of channels2) result.tracks[channel] = [];
    for (const cue of form) {
      const name2 = typeof cue === "string" ? cue : cue.section;
      const repeat = typeof cue === "string" ? 1 : cue.repeat;
      if (!Object.prototype.hasOwnProperty.call(parts, name2)) throw new Error(`Unknown music section: ${name2}`);
      if (!Number.isInteger(repeat) || repeat < 1 || repeat > 16) throw new Error("Music section repeat must be an integer from 1 to 16");
      for (let i = 0; i < repeat; i++) {
        const beats = parts[name2].bars * beatsPerBar;
        if (result.bars + parts[name2].bars > 512) throw new Error("Music arrangement exceeds 512 bars");
        result.sections.push({ name: name2, startBeat: result.bars * beatsPerBar, beats });
        result.bars += parts[name2].bars;
        for (const channel of channels2) {
          const events = parsed[name2][channel] ?? [];
          const duration = events.reduce((sum, e) => sum + e.beats, 0);
          const offset = result.tracks[channel].length;
          result.tracks[channel].push(...events.map((e, index2) => ({ ...e, stepId: offset + index2 })));
          if (duration < beats) result.tracks[channel].push({ stepId: -1, pitch: 0, beats: beats - duration, isRest: true, isDrum: false });
        }
      }
    }
    return result;
  }

  // src/voice_synth.ts
  var noiseBuffers = /* @__PURE__ */ new WeakMap();
  function bounded(value, low, high, label) {
    if (!Number.isFinite(value) || value < low || value > high)
      throw new Error(`Voice ${label} must be between ${low} and ${high}`);
  }
  function validateEnvelope(env) {
    for (const key2 of ["attack", "decay", "release"]) bounded(env[key2], 0, 5, key2);
    bounded(env.sustain, 0, 1, "sustain");
  }
  function validateFilter(filter2) {
    if (!["lowpass", "highpass", "bandpass", "notch"].includes(filter2.type)) throw new Error("Unknown voice filter");
    bounded(filter2.cutoff, 20, 2e4, "filter cutoff");
    bounded(filter2.q, 0.1, 10, "filter q");
    bounded(filter2.attack, 0, 5, "filter attack");
    if (filter2.start !== void 0) bounded(filter2.start, 20, 2e4, "filter start");
    if (filter2.lfo !== void 0) validateFilterLfo(filter2.lfo);
  }
  function validateVoice(voice) {
    bounded(voice.volume, 0, 0.5, "volume");
    validateEnvelope(voice.envelope);
    if (Object.keys(voice.envelopes).length > 8) throw new Error("Voice supports at most eight envelopes");
    for (const env of Object.values(voice.envelopes)) validateEnvelope(env);
    if (voice.filter) validateFilter(voice.filter);
    if (voice.effects) validateFilter(voice.effects.filter);
    if (voice.vibrato) {
      bounded(voice.vibrato.rate, 0.1, 12, "vibrato rate");
      bounded(voice.vibrato.depth, 0, 50, "vibrato depth");
      bounded(voice.vibrato.delay, 0, 10, "vibrato delay");
      bounded(voice.vibrato.attack, 0, 5, "vibrato attack");
    }
    if (voice.layers.length < 1 || voice.layers.length > 8 || !voice.layers.some((layer2) => layer2.level > 0)) throw new Error("Voice needs 1-8 audible layers");
    if (voice.fm) {
      bounded(voice.fm.ratio, 0.125, 16, "modulator ratio");
      bounded(voice.fm.depth, 0, 8, "modulator depth");
      validateEnvelope(voice.fm.envelope);
      if (!voice.layers.some((layer2) => layer2.kind === "oscillator" && layer2.level > 0))
        throw new Error("Voice FM needs an oscillator layer with a positive level");
    }
    for (const layer2 of voice.layers) {
      if (layer2.kind !== "noise" && layer2.kind !== "oscillator") throw new Error("Unknown voice layer");
      if (layer2.kind === "oscillator" && !["sine", "triangle", "sawtooth", "square"].includes(layer2.wave ?? ""))
        throw new Error("Unknown voice waveform");
      if (layer2.kind === "noise" && (layer2.ratio !== 1 || layer2.detune !== 0))
        throw new Error("Noise layers do not have ratio or detune");
      bounded(layer2.ratio, 0.125, 16, "ratio");
      bounded(layer2.detune, -100, 100, "detune");
      bounded(layer2.level, 0, 1, "layer level");
      if (layer2.envelope && !Object.prototype.hasOwnProperty.call(voice.envelopes, layer2.envelope))
        throw new Error(`Unknown voice envelope: ${layer2.envelope}`);
      if (layer2.filter) validateFilter(layer2.filter);
    }
  }
  function envelope(param, env, time, gate, peak) {
    const scale = Math.min(1, gate / Math.max(1e-6, env.attack + env.decay));
    const attack = env.attack * scale, decay = env.decay * scale;
    param.setValueAtTime(0, time);
    if (attack > 0) param.linearRampToValueAtTime(peak, time + attack);
    else param.setValueAtTime(peak, time);
    if (decay > 0) param.linearRampToValueAtTime(peak * env.sustain, time + attack + decay);
    else param.setValueAtTime(peak * env.sustain, time + attack);
    param.setValueAtTime(peak * env.sustain, time + gate);
    if (env.release > 0) param.linearRampToValueAtTime(0, time + gate + env.release);
    else param.setValueAtTime(0, time + gate);
  }
  function makeFilter(ctx2, def, time, gate) {
    const node = ctx2.createBiquadFilter();
    node.type = def.type;
    const ceiling = ctx2.sampleRate * 0.45;
    node.frequency.setValueAtTime(Math.min(def.start ?? def.cutoff, ceiling), time);
    if (def.start !== void 0 && def.attack > 0)
      node.frequency.exponentialRampToValueAtTime(Math.min(def.cutoff, ceiling), time + Math.min(gate, def.attack));
    else node.frequency.setValueAtTime(Math.min(def.cutoff, ceiling), time);
    node.Q.setValueAtTime(def.q, time);
    return node;
  }
  function noiseBuffer(ctx2) {
    const cached = noiseBuffers.get(ctx2);
    if (cached) return cached;
    const buffer = ctx2.createBuffer(1, Math.ceil(ctx2.sampleRate), ctx2.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
    noiseBuffers.set(ctx2, buffer);
    return buffer;
  }
  function playModeledVoice(ctx2, voice, frequency, time, gate, destination, chordGain = 1, bpm = 120) {
    scheduleVoice(ctx2, voice, frequency, time, gate, destination, chordGain, false, bpm);
  }
  function holdModeledVoice(ctx2, voice, frequency, destination, gain, bpm = 120) {
    return scheduleVoice(ctx2, voice, frequency, ctx2.currentTime, 60, destination, gain, true, bpm) ?? (() => {
    });
  }
  function scheduleVoice(ctx2, voice, frequency, time, gate, destination, chordGain, held, bpm) {
    if (!Number.isFinite(frequency) || frequency <= 0 || !Number.isFinite(gate) || gate <= 0)
      throw new Error("Voice needs a positive finite pitch and note duration");
    const amplitude = ctx2.createGain();
    envelope(amplitude.gain, voice.envelope, time, gate, voice.volume * chordGain);
    amplitude.connect(destination);
    const nodes = [amplitude];
    const modulators = [];
    const addFilter = (def, target) => {
      const filter2 = makeFilter(ctx2, def, time, gate);
      filter2.connect(target);
      nodes.push(filter2);
      if (def.lfo && (def.lfo.depth ?? 1) > 0) {
        const modulator = ctx2.createOscillator();
        const amount = ctx2.createGain();
        modulator.type = def.lfo.wave ?? "sine";
        modulator.frequency.setValueAtTime(filterLfoRate(def.lfo, bpm), time);
        amount.gain.setValueAtTime((def.lfo.depth ?? 1) * 1200, time);
        modulator.connect(amount);
        amount.connect(filter2.detune);
        modulators.push(modulator);
        nodes.push(amount);
      }
      return filter2;
    };
    const effectsOutput = voice.effects ? addFilter(voice.effects.filter, amplitude) : amplitude;
    const root = voice.filter ? addFilter(voice.filter, effectsOutput) : effectsOutput;
    const sources = [];
    const oscillators = [];
    let carrierPitch = 0;
    const gates = held ? [{ param: amplitude.gain, env: voice.envelope, peak: voice.volume * chordGain }] : [];
    const total = voice.layers.reduce((sum, layer2) => sum + layer2.level, 0);
    const end = time + gate + voice.envelope.release + 5e-3;
    for (const layer2 of voice.layers) {
      if (layer2.level === 0) continue;
      let source;
      if (layer2.kind === "oscillator") {
        const pitch = frequency * layer2.ratio * Math.pow(2, layer2.detune / 1200);
        if (pitch >= ctx2.sampleRate * 0.49) continue;
        if (!layer2.wave) throw new Error("Voice oscillator needs a waveform");
        const oscillator = ctx2.createOscillator();
        oscillator.type = layer2.wave;
        oscillator.frequency.setValueAtTime(pitch, time);
        if (!oscillators.length) carrierPitch = pitch;
        oscillators.push(oscillator);
        source = oscillator;
      } else {
        const noise3 = ctx2.createBufferSource();
        noise3.buffer = noiseBuffer(ctx2);
        noise3.loop = true;
        source = noise3;
      }
      const level = ctx2.createGain();
      const env = layer2.envelope ? voice.envelopes[layer2.envelope] : void 0;
      if (env) {
        envelope(level.gain, env, time, gate, layer2.level / total);
        if (held) gates.push({ param: level.gain, env, peak: layer2.level / total });
      } else level.gain.setValueAtTime(layer2.level / total, time);
      if (layer2.filter) {
        source.connect(addFilter(layer2.filter, level));
      } else source.connect(level);
      level.connect(root);
      nodes.push(level);
      sources.push(source);
    }
    const fm = voice.fm;
    const modulatorPitch = carrierPitch * (fm?.ratio ?? 0);
    if (fm && oscillators.length && modulatorPitch < ctx2.sampleRate * 0.45) {
      const deviation = Math.min(fm.depth * modulatorPitch, ctx2.sampleRate * 0.48 - carrierPitch);
      if (deviation > 0) {
        const modulator = ctx2.createOscillator();
        modulator.frequency.setValueAtTime(modulatorPitch, time);
        const depth = ctx2.createGain();
        envelope(depth.gain, fm.envelope, time, gate, deviation);
        if (held) gates.push({ param: depth.gain, env: fm.envelope, peak: deviation });
        modulator.connect(depth);
        depth.connect(oscillators[0].frequency);
        nodes.push(depth);
        modulators.push(modulator);
      }
    }
    const vibrato = voice.vibrato;
    if (vibrato && vibrato.depth > 0 && vibrato.delay < gate && oscillators.length) {
      const modulator = ctx2.createOscillator();
      modulator.type = "sine";
      modulator.frequency.setValueAtTime(vibrato.rate, time);
      const depth = ctx2.createGain();
      depth.gain.setValueAtTime(0, time);
      depth.gain.setValueAtTime(0, time + vibrato.delay);
      const bloom = Math.min(vibrato.attack, gate - vibrato.delay);
      if (bloom > 0) depth.gain.linearRampToValueAtTime(vibrato.depth, time + vibrato.delay + bloom);
      else depth.gain.setValueAtTime(vibrato.depth, time + vibrato.delay);
      modulator.connect(depth);
      for (const oscillator of oscillators) depth.connect(oscillator.detune);
      nodes.push(depth);
      modulators.push(modulator);
    }
    for (const modulator of modulators) {
      modulator.start(time);
      modulator.stop(end);
    }
    let pending = sources.length;
    const cleanup = () => {
      for (const node of nodes) node.disconnect();
      for (const modulator of modulators) modulator.disconnect();
    };
    if (!pending) {
      cleanup();
      return;
    }
    for (const source of sources) {
      source.onended = () => {
        source.disconnect();
        if (--pending === 0) cleanup();
      };
      source.start(time);
      source.stop(end);
    }
    if (!held) return;
    let released = false;
    return () => {
      const now = ctx2.currentTime;
      if (released || now >= time + gate || pending === 0) return;
      released = true;
      const age = Math.max(0, now - time);
      for (const { param, env, peak } of gates) {
        const value = age < env.attack ? age / env.attack : age < env.attack + env.decay ? 1 - (1 - env.sustain) * (age - env.attack) / env.decay : env.sustain;
        if (typeof param.cancelAndHoldAtTime === "function") param.cancelAndHoldAtTime(now);
        else {
          param.cancelScheduledValues(now);
          param.setValueAtTime(peak * value, now);
        }
        const release = Math.max(5e-3, env.release);
        param.linearRampToValueAtTime(0, now + release);
      }
      const stop = now + Math.max(5e-3, voice.envelope.release) + 5e-3;
      for (const source of sources) source.stop(stop);
      for (const modulator of modulators) modulator.stop(stop);
    };
  }

  // src/sampled_voice.ts
  var sampleCache = /* @__PURE__ */ new WeakMap();
  var nextNativeSampleId = 1e4;
  function getCache(ctx2) {
    let map = sampleCache.get(ctx2);
    if (!map) {
      map = /* @__PURE__ */ new Map();
      sampleCache.set(ctx2, map);
    }
    return map;
  }
  function zoneKey(zone) {
    const s = zone.source;
    if (s.kind === "encoded") {
      return `enc:${s.format}:${s.data_base64.length}:${s.data_base64.slice(0, 32)}`;
    }
    if (s.kind === "pcm") {
      return `pcm:${zone.root_hz.toFixed(3)}:${s.duration}:${JSON.stringify(s.steps)}`;
    }
    return `proc:${s.model}:${zone.root_hz.toFixed(3)}:${s.duration}:${s.brightness}:${s.damping}:${s.breath}:${s.body}:${s.drone}`;
  }
  function bounded2(value, low, high, label) {
    if (!Number.isFinite(value) || value < low || value > high) {
      throw new Error(`SampledVoice ${label} must be between ${low} and ${high}`);
    }
  }
  function validateEnvelope2(env) {
    for (const key2 of ["attack", "decay", "release"]) bounded2(env[key2], 0, 5, key2);
    bounded2(env.sustain, 0, 1, "sustain");
  }
  function validateFilter2(filter2) {
    if (!["lowpass", "highpass", "bandpass", "notch"].includes(filter2.type)) {
      throw new Error("Unknown sampled voice filter");
    }
    bounded2(filter2.cutoff, 20, 2e4, "filter cutoff");
    bounded2(filter2.q, 0.1, 10, "filter q");
    bounded2(filter2.attack, 0, 5, "filter attack");
    if (filter2.start !== void 0) bounded2(filter2.start, 20, 2e4, "filter start");
    if (filter2.lfo !== void 0) validateFilterLfo(filter2.lfo);
  }
  function validateSampledVoice(voice) {
    bounded2(voice.volume, 0, 0.5, "volume");
    validateEnvelope2(voice.envelope);
    if (voice.filter) validateFilter2(voice.filter);
    if (voice.effects) validateFilter2(voice.effects.filter);
    if (voice.vibrato) {
      bounded2(voice.vibrato.rate, 0.1, 12, "vibrato rate");
      bounded2(voice.vibrato.depth, 0, 50, "vibrato depth");
      bounded2(voice.vibrato.delay, 0, 10, "vibrato delay");
      bounded2(voice.vibrato.attack, 0, 5, "vibrato attack");
    }
    if (!Array.isArray(voice.zones) || voice.zones.length < 1 || voice.zones.length > 16) {
      throw new Error("SampledVoice needs 1-16 zones");
    }
  }
  function makeRng(seed) {
    let s = seed >>> 0 || 1;
    return () => {
      s ^= s << 13;
      s ^= s >>> 17;
      s ^= s << 5;
      return (s >>> 0) / 4294967296 * 2 - 1;
    };
  }
  var FormantBiquad = class {
    constructor(type, freq, q, rate, gainDb = 0) {
      this.b0 = 1;
      this.b1 = 0;
      this.b2 = 0;
      this.a1 = 0;
      this.a2 = 0;
      this.z1 = 0;
      this.z2 = 0;
      const w0 = 2 * Math.PI * Math.min(freq, rate * 0.44) / rate;
      const cos = Math.cos(w0);
      const sin = Math.sin(w0);
      const alpha = sin / (2 * Math.max(0.25, q));
      let b0 = 1, b1 = 0, b2 = 0, a0 = 1, a1 = 0, a2 = 0;
      if (type === "bandpass") {
        b0 = alpha;
        b1 = 0;
        b2 = -alpha;
        a0 = 1 + alpha;
        a1 = -2 * cos;
        a2 = 1 - alpha;
      } else if (type === "lowpass") {
        b0 = (1 - cos) * 0.5;
        b1 = 1 - cos;
        b2 = (1 - cos) * 0.5;
        a0 = 1 + alpha;
        a1 = -2 * cos;
        a2 = 1 - alpha;
      } else {
        const A = Math.pow(10, gainDb / 40);
        b0 = 1 + alpha * A;
        b1 = -2 * cos;
        b2 = 1 - alpha * A;
        a0 = 1 + alpha / A;
        a1 = -2 * cos;
        a2 = 1 - alpha / A;
      }
      this.b0 = b0 / a0;
      this.b1 = b1 / a0;
      this.b2 = b2 / a0;
      this.a1 = a1 / a0;
      this.a2 = a2 / a0;
    }
    process(x) {
      const y = this.b0 * x + this.z1;
      this.z1 = this.b1 * x - this.a1 * y + this.z2;
      this.z2 = this.b2 * x - this.a2 * y;
      return y;
    }
  };
  function alignLoopWindow(rootHz, durationSec, loopStart, loopEnd) {
    if (loopStart === void 0 || loopEnd === void 0 || loopEnd <= loopStart) return null;
    const period = 1 / Math.max(20, rootHz);
    const startCycles = Math.max(1, Math.round(loopStart / period));
    let endCycles = Math.round(loopEnd / period);
    const maxCycles = Math.floor((durationSec - 0.02) / period);
    if (endCycles > maxCycles) endCycles = maxCycles;
    if (endCycles <= startCycles + 4) return null;
    return { start: startCycles * period, end: endCycles * period };
  }
  function bakeProceduralSample(sampleRate, rootHz, params) {
    const length = Math.max(256, Math.min(Math.round(params.duration * sampleRate), sampleRate * 10));
    const out = new Float32Array(length);
    const rand = makeRng(Math.round(rootHz * 100) + params.model.length * 997);
    const brightness = Math.max(0, Math.min(1, params.brightness));
    const damping = Math.max(0, Math.min(1, params.damping));
    const breath = Math.max(0, Math.min(1, params.breath));
    const body = Math.max(0, Math.min(1, params.body));
    const drone = Math.max(0, Math.min(1, params.drone));
    const twoPi = 2 * Math.PI;
    if (params.model === "plucked_string") {
      const period = sampleRate / rootHz;
      const delayLen = Math.max(4, Math.floor(period));
      const frac = period - delayLen;
      const ring = new Float32Array(delayLen + 2);
      const pickPos = Math.max(2, Math.floor(delayLen * (0.18 + 0.16 * (1 - brightness))));
      const exciteLp = new FormantBiquad("lowpass", 1400 + brightness * 3800, 0.7, sampleRate);
      for (let i = 0; i < delayLen; i++) {
        const tri = i < pickPos ? i / pickPos : (delayLen - i) / Math.max(1, delayLen - pickPos);
        const raw = (tri * 2 - 1) * 0.65 + rand() * 0.35;
        ring[i] = exciteLp.process(raw);
      }
      for (let i = delayLen - 1; i >= pickPos; i--) {
        ring[i] -= ring[i - pickPos] * 0.35;
      }
      const body1 = new FormantBiquad("bandpass", 210, 2.2, sampleRate);
      const body2 = new FormantBiquad("bandpass", 460, 2.5, sampleRate);
      const warmOut = new FormantBiquad("lowpass", 2800 + brightness * 3400, 0.7, sampleRate);
      const decay = 0.9982 - damping * 42e-4;
      const blend2 = 0.42 + brightness * 0.3;
      let idx = 0;
      let prev = 0;
      for (let i = 0; i < length; i++) {
        const nextIdx = (idx + 1) % delayLen;
        const cur = ring[idx];
        const nxt = ring[nextIdx];
        const interp = cur * (1 - frac) + nxt * frac;
        const filtered = decay * (interp * blend2 + prev * (1 - blend2));
        prev = interp;
        ring[idx] = filtered;
        idx = nextIdx;
        const res = body1.process(filtered) * 0.45 + body2.process(filtered) * 0.28;
        const mixed = filtered * (1 - body * 0.25) + res * (0.25 + body * 0.65);
        const atk = Math.min(1, i / (sampleRate * 25e-4));
        out[i] = warmOut.process(mixed) * atk;
      }
    } else if (params.model === "wind_reed") {
      const chiffFilter = new FormantBiquad("bandpass", rootHz * 2.2, 2.8, sampleRate);
      const airFilter = new FormantBiquad("bandpass", rootHz * 2.8 + 600, 1.8, sampleRate);
      const warmLp = new FormantBiquad("lowpass", 2400 + brightness * 2800, 0.7, sampleRate);
      const harmonics = [
        1,
        0.26 + brightness * 0.16,
        0.08 + brightness * 0.1,
        0.03 + brightness * 0.05,
        0.01 + brightness * 0.02
      ];
      for (let i = 0; i < length; i++) {
        const t = i / sampleRate;
        const onset = Math.min(1, t / 0.04);
        const chiffEnv = Math.exp(-t * 36) * (1 - Math.exp(-t * 240));
        const w = twoPi * rootHz * t;
        let tone = 0;
        for (let h = 0; h < harmonics.length; h++) {
          tone += harmonics[h] * Math.sin(w * (h + 1));
        }
        const n = rand();
        const chiff = chiffFilter.process(n) * chiffEnv * (0.22 + breath * 0.7);
        const air = airFilter.process(n) * (0.015 + breath * 0.08) * onset;
        out[i] = warmLp.process(tone * 0.62 * onset + chiff + air);
      }
    } else if (params.model === "bagpipe") {
      const f1 = new FormantBiquad("peaking", 960, 2.2, sampleRate, 4.5);
      const f2 = new FormantBiquad("peaking", 2050, 2.5, sampleRate, 3.5 * (0.4 + brightness * 0.6));
      const chanterLp = new FormantBiquad("lowpass", 2500 + brightness * 1800, 0.75, sampleRate);
      const droneLp = new FormantBiquad("lowpass", 780 + brightness * 350, 0.7, sampleRate);
      const chanterH = [0.75, 0.92, 0.78, 0.58, 0.44, 0.3, 0.2, 0.12, 0.07, 0.04];
      const droneH = [0.85, 0.52, 0.32, 0.18, 0.09];
      for (let i = 0; i < length; i++) {
        const t = i / sampleRate;
        const onset = Math.min(1, t / 0.022);
        const w = twoPi * rootHz * t;
        let reed = 0;
        for (let h = 0; h < chanterH.length; h++) {
          reed += chanterH[h] * Math.sin(w * (h + 1));
        }
        const chanter = chanterLp.process(f2.process(f1.process(reed * 0.32))) * onset;
        let droneSig = 0;
        if (drone > 1e-3) {
          let d = 0;
          const wd = w * 0.5;
          for (let h = 0; h < droneH.length; h++) {
            d += droneH[h] * Math.sin(wd * (h + 1));
          }
          droneSig = droneLp.process(d * 0.25) * drone * 0.42 * onset;
        }
        out[i] = chanter + droneSig;
      }
    } else if (params.model === "bowed_string") {
      const body1 = new FormantBiquad("peaking", 260, 1.8, sampleRate, 4 * body);
      const body2 = new FormantBiquad("peaking", 520, 2, sampleRate, 3 * body);
      const warmLp = new FormantBiquad("lowpass", 1600 + brightness * 2e3, 0.7, sampleRate);
      const stringH = [1, 0.58, 0.34, 0.2, 0.12, 0.07, 0.04, 0.02];
      for (let i = 0; i < length; i++) {
        const t = i / sampleRate;
        const bowEnv = Math.min(1, t / 0.065);
        const w = twoPi * rootHz * t;
        let tone = 0;
        for (let h = 0; h < stringH.length; h++) {
          tone += stringH[h] * Math.sin(w * (h + 1));
        }
        out[i] = warmLp.process(body2.process(body1.process(tone * 0.48))) * bowEnv;
      }
    } else {
      const flare = new FormantBiquad("peaking", 720 + brightness * 420, 1.8, sampleRate, 4.5);
      const lp = new FormantBiquad("lowpass", 1700 + brightness * 2200, 0.75, sampleRate);
      for (let i = 0; i < length; i++) {
        const t = i / sampleRate;
        const lip = Math.min(1, t / 0.055);
        const w = twoPi * rootHz * t;
        const brass = Math.sin(w) * 0.72 + Math.sin(2 * w) * (0.42 * lip) + Math.sin(3 * w) * (0.24 * lip * brightness) + Math.sin(4 * w) * (0.12 * lip * brightness) + Math.sin(5 * w) * (0.06 * lip * brightness);
        out[i] = lp.process(flare.process(brass * 0.55));
      }
    }
    let peak = 0;
    for (let i = 0; i < length; i++) {
      const a = Math.abs(out[i]);
      if (a > peak) peak = a;
    }
    if (peak > 1e-6) {
      const scale = 0.85 / peak;
      for (let i = 0; i < length; i++) out[i] *= scale;
    }
    return out;
  }
  function bakePcmRecipe(sampleRate, rootHz, duration, steps) {
    const length = Math.max(256, Math.min(Math.round(duration * sampleRate), sampleRate * 10));
    const out = new Float32Array(length);
    const rand = makeRng(Math.round(rootHz * 100) + steps.length * 1319);
    const twoPi = 2 * Math.PI;
    for (const step of steps) {
      if (step.op === "harmonics") {
        const freq = rootHz * step.ratio;
        const lp = step.cutoff ? new FormantBiquad("lowpass", step.cutoff, 0.75, sampleRate) : null;
        const atkSamples = Math.max(1, step.attack * sampleRate);
        for (let i = 0; i < length; i++) {
          const t = i / sampleRate;
          const env = step.attack > 0 ? Math.min(1, i / atkSamples) : 1;
          const w = twoPi * freq * t;
          let s = 0;
          for (let h = 0; h < step.weights.length; h++) {
            const hFreq = freq * (h + 1);
            if (hFreq >= sampleRate * 0.45) break;
            s += step.weights[h] * Math.sin(w * (h + 1));
          }
          const shaped = lp ? lp.process(s) : s;
          out[i] += shaped * step.level * env;
        }
      } else if (step.op === "pluck") {
        const period = sampleRate / rootHz;
        const delayLen = Math.max(4, Math.floor(period));
        const frac = period - delayLen;
        const ring = new Float32Array(delayLen + 2);
        const pickPos = Math.max(2, Math.floor(delayLen * step.pick));
        const exciteLp = new FormantBiquad("lowpass", 1400 + step.brightness * 3800, 0.7, sampleRate);
        for (let i = 0; i < delayLen; i++) {
          const tri = i < pickPos ? i / pickPos : (delayLen - i) / Math.max(1, delayLen - pickPos);
          ring[i] = exciteLp.process((tri * 2 - 1) * 0.65 + rand() * 0.35);
        }
        for (let i = delayLen - 1; i >= pickPos; i--) {
          ring[i] -= ring[i - pickPos] * 0.35;
        }
        const decay = 0.9982 - step.damping * 42e-4;
        const blend2 = 0.42 + step.brightness * 0.3;
        let idx = 0;
        let prev = 0;
        for (let i = 0; i < length; i++) {
          const nextIdx = (idx + 1) % delayLen;
          const interp = ring[idx] * (1 - frac) + ring[nextIdx] * frac;
          const filtered = decay * (interp * blend2 + prev * (1 - blend2));
          prev = interp;
          ring[idx] = filtered;
          idx = nextIdx;
          const atk = Math.min(1, i / (sampleRate * 25e-4));
          out[i] += filtered * step.level * atk;
        }
      } else if (step.op === "chiff") {
        const bp = new FormantBiquad("bandpass", step.freq, step.q, sampleRate);
        for (let i = 0; i < length; i++) {
          const t = i / sampleRate;
          const env = Math.exp(-t * step.decay) * (1 - Math.exp(-t * 240));
          out[i] += bp.process(rand()) * env * step.level;
        }
      } else if (step.op === "air") {
        const bp = new FormantBiquad("bandpass", step.freq, step.q, sampleRate);
        const atkSamples = Math.max(1, step.attack * sampleRate);
        for (let i = 0; i < length; i++) {
          const env = step.attack > 0 ? Math.min(1, i / atkSamples) : 1;
          out[i] += bp.process(rand()) * step.level * env;
        }
      } else if (step.op === "formant") {
        const kind = step.kind === "bandpass" ? "bandpass" : "peaking";
        const f = new FormantBiquad(kind, step.freq, step.q, sampleRate, step.gain);
        for (let i = 0; i < length; i++) out[i] = f.process(out[i]);
      } else if (step.op === "body") {
        const bp = new FormantBiquad("bandpass", step.freq, step.q, sampleRate);
        const dry = 1 - step.mix * 0.35;
        for (let i = 0; i < length; i++) {
          out[i] = out[i] * dry + bp.process(out[i]) * step.mix;
        }
      } else if (step.op === "filter") {
        const kind = step.kind === "bandpass" ? "bandpass" : "lowpass";
        const f = new FormantBiquad(kind, step.cutoff, step.q, sampleRate);
        for (let i = 0; i < length; i++) out[i] = f.process(out[i]);
      } else if (step.op === "normalize") {
        let peak = 0;
        for (let i = 0; i < length; i++) {
          const a = Math.abs(out[i]);
          if (a > peak) peak = a;
        }
        if (peak > 1e-6) {
          const scale = step.peak / peak;
          for (let i = 0; i < length; i++) out[i] *= scale;
        }
      }
    }
    return out;
  }
  function base64ToArrayBuffer(b64) {
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return bytes.buffer;
  }
  function resolveSampleBuffer(ctx2, zone) {
    const cache = getCache(ctx2);
    const key2 = zoneKey(zone);
    const existing = cache.get(key2);
    if (existing) return existing;
    const entry = {};
    cache.set(key2, entry);
    if (zone.source.kind === "procedural") {
      const pcm = bakeProceduralSample(ctx2.sampleRate, zone.root_hz, zone.source);
      const buffer = ctx2.createBuffer(1, pcm.length, ctx2.sampleRate);
      buffer.getChannelData(0).set(pcm);
      entry.buffer = buffer;
      const aligned = alignLoopWindow(zone.root_hz, zone.source.duration, zone.loop_start, zone.loop_end);
      if (aligned) {
        entry.loopStart = aligned.start;
        entry.loopEnd = aligned.end;
      }
      return entry;
    }
    if (zone.source.kind === "pcm") {
      const pcm = bakePcmRecipe(ctx2.sampleRate, zone.root_hz, zone.source.duration, zone.source.steps);
      const buffer = ctx2.createBuffer(1, pcm.length, ctx2.sampleRate);
      buffer.getChannelData(0).set(pcm);
      entry.buffer = buffer;
      const aligned = alignLoopWindow(zone.root_hz, zone.source.duration, zone.loop_start, zone.loop_end);
      if (aligned) {
        entry.loopStart = aligned.start;
        entry.loopEnd = aligned.end;
      }
      return entry;
    }
    const nativeDecode = globalThis.__runeAudioDecodeSample;
    if (typeof nativeDecode === "function") {
      const id = nextNativeSampleId++;
      nativeDecode(id, zone.source.format, zone.source.data_base64);
      entry.nativeId = id;
      entry.loopStart = zone.loop_start;
      entry.loopEnd = zone.loop_end;
      return entry;
    }
    if (typeof ctx2.decodeAudioData === "function") {
      const raw = base64ToArrayBuffer(zone.source.data_base64);
      entry.loopStart = zone.loop_start;
      entry.loopEnd = zone.loop_end;
      entry.decoding = ctx2.decodeAudioData(raw).then((decoded) => {
        entry.buffer = decoded;
        return decoded;
      }).catch(() => null);
    }
    return entry;
  }
  function prewarmSampledVoices(ctx2, voices) {
    if (!voices) return;
    for (const voice of Object.values(voices)) {
      for (const zone of voice.zones) {
        resolveSampleBuffer(ctx2, zone);
      }
    }
  }
  function selectZone(zones, frequency) {
    for (const zone of zones) {
      const lowOk = zone.low_hz === void 0 || frequency >= zone.low_hz * 0.99;
      const highOk = zone.high_hz === void 0 || frequency <= zone.high_hz * 1.01;
      if (lowOk && highOk) return zone;
    }
    let best = zones[0];
    let bestDist = Math.abs(Math.log2(frequency / best.root_hz));
    for (let i = 1; i < zones.length; i++) {
      const dist = Math.abs(Math.log2(frequency / zones[i].root_hz));
      if (dist < bestDist) {
        bestDist = dist;
        best = zones[i];
      }
    }
    return best;
  }
  function applyEnvelope(param, env, time, gate, peak) {
    const scale = Math.min(1, gate / Math.max(1e-6, env.attack + env.decay));
    const attack = env.attack * scale;
    const decay = env.decay * scale;
    param.setValueAtTime(0, time);
    if (attack > 0) param.linearRampToValueAtTime(peak, time + attack);
    else param.setValueAtTime(peak, time);
    if (decay > 0) param.linearRampToValueAtTime(peak * env.sustain, time + attack + decay);
    else param.setValueAtTime(peak * env.sustain, time + attack);
    param.setValueAtTime(peak * env.sustain, time + gate);
    if (env.release > 0) param.linearRampToValueAtTime(0, time + gate + env.release);
    else param.setValueAtTime(0, time + gate);
  }
  function makeFilter2(ctx2, def, time, gate) {
    const node = ctx2.createBiquadFilter();
    node.type = def.type;
    const ceiling = ctx2.sampleRate * 0.45;
    node.frequency.setValueAtTime(Math.min(def.start ?? def.cutoff, ceiling), time);
    if (def.start !== void 0 && def.attack > 0) {
      node.frequency.exponentialRampToValueAtTime(
        Math.min(def.cutoff, ceiling),
        time + Math.min(gate, def.attack)
      );
    } else {
      node.frequency.setValueAtTime(Math.min(def.cutoff, ceiling), time);
    }
    node.Q.setValueAtTime(def.q, time);
    return node;
  }
  function playSampledVoice(ctx2, voice, frequency, time, gate, destination, chordGain = 1, bpm = 120) {
    if (!Number.isFinite(frequency) || frequency <= 0 || !Number.isFinite(gate) || gate <= 0) {
      throw new Error("SampledVoice needs a positive finite pitch and note duration");
    }
    const zone = selectZone(voice.zones, frequency);
    const cached = resolveSampleBuffer(ctx2, zone);
    if (!cached.buffer && cached.nativeId === void 0) {
      return;
    }
    const amplitude = ctx2.createGain();
    applyEnvelope(amplitude.gain, voice.envelope, time, gate, voice.volume * zone.gain * chordGain);
    amplitude.connect(destination);
    let target = amplitude;
    const stopAt = time + gate + voice.envelope.release + 0.02;
    const addFilter = (def, next2) => {
      const filter2 = makeFilter2(ctx2, def, time, gate);
      filter2.connect(next2);
      if (def.lfo && (def.lfo.depth ?? 1) > 0) {
        const lfoDepth = def.lfo.depth ?? 1;
        const lfo = ctx2.createOscillator();
        const depth = ctx2.createGain();
        lfo.type = def.lfo.wave ?? "sine";
        lfo.frequency.setValueAtTime(filterLfoRate(def.lfo, bpm), time);
        depth.gain.setValueAtTime(lfoDepth * 1200, time);
        lfo.connect(depth);
        depth.connect(filter2.detune);
        lfo.start(time);
        lfo.stop(stopAt);
      }
      return filter2;
    };
    if (voice.effects) target = addFilter(voice.effects.filter, target);
    if (voice.filter) target = addFilter(voice.filter, target);
    const source = ctx2.createBufferSource();
    if (cached.nativeId !== void 0) {
      source.__nativeBufferId = cached.nativeId;
    } else if (cached.buffer) {
      source.buffer = cached.buffer;
    }
    const rate = frequency / zone.root_hz * Math.pow(2, zone.tuning / 1200);
    source.playbackRate.setValueAtTime(Math.max(0.05, Math.min(16, rate)), time);
    const ls = cached.loopStart ?? zone.loop_start;
    const le = cached.loopEnd ?? zone.loop_end;
    if (ls !== void 0 && le !== void 0 && le > ls) {
      source.loop = true;
      source.loopStart = ls;
      source.loopEnd = le;
    }
    source.connect(target);
    if (voice.vibrato && voice.vibrato.depth > 0 && source.detune) {
      const lfo = ctx2.createOscillator();
      const depth = ctx2.createGain();
      lfo.type = "sine";
      lfo.frequency.setValueAtTime(voice.vibrato.rate, time);
      const delayAt = time + voice.vibrato.delay;
      depth.gain.setValueAtTime(0, time);
      depth.gain.setValueAtTime(0, delayAt);
      if (voice.vibrato.attack > 0) {
        depth.gain.linearRampToValueAtTime(voice.vibrato.depth, delayAt + voice.vibrato.attack);
      } else {
        depth.gain.setValueAtTime(voice.vibrato.depth, delayAt);
      }
      lfo.connect(depth);
      depth.connect(source.detune);
      lfo.start(time);
      lfo.stop(stopAt);
    }
    source.start(time);
    source.stop(stopAt);
  }

  // src/audio.ts
  var audioCtx = null;
  var stepIndex = 0;
  var masterGain = null;
  var audioMuted = false;
  var syncPageAudio = true;
  var playbackUnlocked = true;
  var pendingMusic = null;
  function configureAudioHost(options) {
    syncPageAudio = options.syncPage;
    playbackUnlocked = !options.deferPlayback;
    pendingMusic = null;
    audioSync.configure({ getAudioContext: () => audioCtx, syncPage: syncPageAudio });
  }
  function unlockAudio() {
    playbackUnlocked = true;
    const context = getAudioContext();
    const track = pendingMusic;
    pendingMusic = null;
    if (track) {
      playMusic(track.track, track.beat, track.fade);
      if (track.tempo !== void 0) setMusicTempo(track.tempo);
    }
    return context;
  }
  function setAudioMuted(muted) {
    audioMuted = muted;
    if (masterGain && audioCtx) masterGain.gain.setValueAtTime(muted ? 0 : 1, audioCtx.currentTime);
  }
  var sfxMasterGain = null;
  function sfxOutput(ctx2) {
    if (!sfxMasterGain) {
      sfxMasterGain = ctx2.createGain();
      sfxMasterGain.gain.setValueAtTime(0.65, ctx2.currentTime);
      sfxMasterGain.connect(audioOutput(ctx2));
    }
    return sfxMasterGain;
  }
  function audioOutput(ctx2) {
    if (!masterGain) {
      masterGain = ctx2.createGain();
      masterGain.gain.setValueAtTime(audioMuted ? 0 : 1, ctx2.currentTime);
      masterGain.connect(ctx2.destination);
    }
    return masterGain;
  }
  var registeredSounds = {};
  var registeredMusic = {};
  var registeredVoices = /* @__PURE__ */ new Map();
  var registeredSampledVoices = /* @__PURE__ */ new Map();
  var arrangements = /* @__PURE__ */ new Map();
  function registerSounds(definitions2) {
    if (!definitions2) return;
    for (const [key2, val] of Object.entries(definitions2)) {
      registeredSounds[key2.toLowerCase()] = val;
    }
  }
  function unregisterSounds(names) {
    if (!names) return;
    for (const key2 of names) {
      delete registeredSounds[key2.toLowerCase()];
    }
  }
  function unregisterMusic(names) {
    if (!names) return;
    for (const key2 of names) {
      const name2 = key2.toLowerCase();
      delete registeredMusic[name2];
      arrangements.delete(name2);
    }
  }
  function registerMusic(definitions2) {
    if (!definitions2) return;
    for (const [key2, val] of Object.entries(definitions2)) {
      const name2 = key2.toLowerCase();
      for (const voice of Object.values(val.voices ?? {})) {
        validateVoice(voice);
      }
      for (const voice of Object.values(val.sampled_voices ?? {})) {
        validateSampledVoice(voice);
      }
      for (const instrument of Object.values(val.instruments ?? {})) {
        if (instrument.startsWith("voice:") && !Object.prototype.hasOwnProperty.call(val.voices ?? {}, instrument.slice(6).toLowerCase()))
          throw new Error(`Unknown music voice: ${instrument}`);
        if (instrument.startsWith("sample:") && !Object.prototype.hasOwnProperty.call(val.sampled_voices ?? {}, instrument.slice(7).toLowerCase()))
          throw new Error(`Unknown sampled voice: ${instrument}`);
      }
      const arrangement = compileMusicArrangement(val, parseTrackPattern);
      for (const [voiceName, voice] of Object.entries(val.voices ?? {}))
        registeredVoices.set(voiceName.toLowerCase(), voice);
      for (const [voiceName, voice] of Object.entries(val.sampled_voices ?? {}))
        registeredSampledVoices.set(voiceName.toLowerCase(), voice);
      if (arrangement) arrangements.set(name2, arrangement);
      else arrangements.delete(name2);
      registeredMusic[name2] = arrangement ? { ...val, bars: arrangement.bars } : val;
    }
  }
  function getAudioContext() {
    if (!playbackUnlocked || typeof window === "undefined") return null;
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) return null;
    if (!audioCtx) {
      audioCtx = new AudioCtx();
    }
    if (audioCtx && audioCtx.state === "suspended") {
      audioCtx.resume().catch(() => {
      });
    }
    return audioCtx;
  }
  var NOTE_OFFSETS = {
    C: 0,
    D: 2,
    E: 4,
    F: 5,
    G: 7,
    A: 9,
    B: 11
  };
  function parseNoteToFreq(noteStr) {
    const trimmed = noteStr.trim();
    const num = Number(trimmed);
    if (!isNaN(num) && num > 0) return num;
    const match = trimmed.toUpperCase().match(/^([A-G])([#B]?)([0-8])$/);
    if (!match) return 440;
    const [, letter, accidental, octaveStr] = match;
    let semitone = NOTE_OFFSETS[letter] || 0;
    if (accidental === "#") semitone += 1;
    else if (accidental === "B") semitone -= 1;
    const octave = parseInt(octaveStr, 10);
    const midi = (octave + 1) * 12 + semitone;
    return 440 * Math.pow(2, (midi - 69) / 12);
  }
  function playSound(type, arg) {
    if (audioMuted) return;
    const ctx2 = getAudioContext();
    if (!ctx2) return;
    const now = ctx2.currentTime;
    const soundName = String(type || "").trim().toLowerCase();
    if (Object.prototype.hasOwnProperty.call(registeredSounds, soundName)) {
      playCustomSound(ctx2, registeredSounds[soundName], now, arg);
      return;
    }
    switch (soundName) {
      case "laser":
      case "pew":
      case "fire": {
        const osc = ctx2.createOscillator();
        const gain = ctx2.createGain();
        osc.type = "sawtooth";
        osc.frequency.setValueAtTime(880, now);
        osc.frequency.exponentialRampToValueAtTime(110, now + 0.12);
        gain.gain.setValueAtTime(0.25, now);
        gain.gain.exponentialRampToValueAtTime(0.01, now + 0.12);
        osc.connect(gain);
        gain.connect(sfxOutput(ctx2));
        osc.start(now);
        osc.stop(now + 0.13);
        break;
      }
      case "hit":
      case "damage": {
        const osc = ctx2.createOscillator();
        const gain = ctx2.createGain();
        osc.type = "square";
        osc.frequency.setValueAtTime(180, now);
        osc.frequency.exponentialRampToValueAtTime(40, now + 0.09);
        gain.gain.setValueAtTime(0.35, now);
        gain.gain.exponentialRampToValueAtTime(0.01, now + 0.09);
        osc.connect(gain);
        gain.connect(sfxOutput(ctx2));
        osc.start(now);
        osc.stop(now + 0.1);
        break;
      }
      case "explosion":
      case "boom": {
        playNoiseBurst(ctx2, now, 0.35, 800, 60, 0.45);
        break;
      }
      case "step":
      case "move": {
        const steps = [110, 98, 87, 82];
        const freq = steps[stepIndex % steps.length];
        stepIndex += 1;
        const osc = ctx2.createOscillator();
        const gain = ctx2.createGain();
        osc.type = "square";
        osc.frequency.setValueAtTime(freq, now);
        gain.gain.setValueAtTime(0.2, now);
        gain.gain.exponentialRampToValueAtTime(0.01, now + 0.08);
        osc.connect(gain);
        gain.connect(sfxOutput(ctx2));
        osc.start(now);
        osc.stop(now + 0.09);
        break;
      }
      case "coin":
      case "powerup": {
        const osc = ctx2.createOscillator();
        const gain = ctx2.createGain();
        osc.type = "sine";
        osc.frequency.setValueAtTime(587.33, now);
        osc.frequency.setValueAtTime(880, now + 0.08);
        gain.gain.setValueAtTime(0.2, now);
        gain.gain.exponentialRampToValueAtTime(0.01, now + 0.28);
        osc.connect(gain);
        gain.connect(sfxOutput(ctx2));
        osc.start(now);
        osc.stop(now + 0.29);
        break;
      }
      case "gameover": {
        const osc = ctx2.createOscillator();
        const gain = ctx2.createGain();
        osc.type = "sawtooth";
        osc.frequency.setValueAtTime(330, now);
        osc.frequency.linearRampToValueAtTime(293, now + 0.15);
        osc.frequency.linearRampToValueAtTime(261, now + 0.3);
        osc.frequency.linearRampToValueAtTime(196, now + 0.55);
        gain.gain.setValueAtTime(0.3, now);
        gain.gain.exponentialRampToValueAtTime(0.01, now + 0.6);
        osc.connect(gain);
        gain.connect(sfxOutput(ctx2));
        osc.start(now);
        osc.stop(now + 0.62);
        break;
      }
      case "victory":
      case "win": {
        const notes = [523.25, 659.25, 783.99, 1046.5];
        notes.forEach((freq, idx) => {
          const start = now + idx * 0.12;
          const osc = ctx2.createOscillator();
          const gain = ctx2.createGain();
          osc.type = "triangle";
          osc.frequency.setValueAtTime(freq, start);
          gain.gain.setValueAtTime(0.25, start);
          gain.gain.exponentialRampToValueAtTime(0.01, start + 0.15);
          osc.connect(gain);
          gain.connect(sfxOutput(ctx2));
          osc.start(start);
          osc.stop(start + 0.16);
        });
        break;
      }
      case "tone": {
        const freq = typeof arg === "number" ? arg : 440;
        const osc = ctx2.createOscillator();
        const gain = ctx2.createGain();
        osc.type = "sine";
        osc.frequency.setValueAtTime(freq, now);
        gain.gain.setValueAtTime(0.2, now);
        gain.gain.exponentialRampToValueAtTime(0.01, now + 0.15);
        osc.connect(gain);
        gain.connect(sfxOutput(ctx2));
        osc.start(now);
        osc.stop(now + 0.16);
        break;
      }
      default:
        break;
    }
  }
  function playNoiseBurst(ctx2, now, duration, filterStart, filterEnd, volume, filterType = "lowpass", attack = 0) {
    const bufferSize = Math.max(1, Math.floor(ctx2.sampleRate * duration));
    const buffer = ctx2.createBuffer(1, bufferSize, ctx2.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < bufferSize; i += 1) {
      data[i] = Math.random() * 2 - 1;
    }
    const noise3 = ctx2.createBufferSource();
    noise3.buffer = buffer;
    const filter2 = ctx2.createBiquadFilter();
    filter2.type = filterType;
    filter2.frequency.setValueAtTime(Math.max(20, filterStart), now);
    filter2.frequency.exponentialRampToValueAtTime(Math.max(20, filterEnd), now + duration);
    const gain = ctx2.createGain();
    sweepEnvelope(gain.gain, now, duration, volume, attack);
    noise3.connect(filter2);
    filter2.connect(gain);
    gain.connect(sfxOutput(ctx2));
    noise3.start(now);
    noise3.stop(now + duration + 0.01);
  }
  function sweepEnvelope(gain, now, duration, volume, attack) {
    if (attack > 0 && duration > 0 && volume > 0) {
      gain.setValueAtTime(0, now);
      gain.linearRampToValueAtTime(volume, now + Math.min(attack, duration * 0.98));
    } else {
      gain.setValueAtTime(volume, now);
    }
    gain.exponentialRampToValueAtTime(1e-3, now + duration);
  }
  function playCustomSound(ctx2, def, now, arg) {
    const duration = def.duration || 0.12;
    const volume = def.volume !== void 0 ? def.volume : 0.25;
    const wave = (def.wave || "square").toLowerCase();
    if (wave === "noise") {
      const fStart = def.filter?.start_freq || 800;
      const fEnd = def.filter?.end_freq || 60;
      const fType = def.filter?.filter_type || "lowpass";
      playNoiseBurst(ctx2, now, duration, fStart, fEnd, volume, fType, def.attack);
      return;
    }
    if (def.sequence && def.sequence.length > 0) {
      let offset = 0;
      for (const [freq, noteDur] of def.sequence) {
        const start = now + offset;
        const osc2 = ctx2.createOscillator();
        const gain2 = ctx2.createGain();
        osc2.type = wave || "square";
        osc2.frequency.setValueAtTime(freq, start);
        gain2.gain.setValueAtTime(volume, start);
        gain2.gain.exponentialRampToValueAtTime(0.01, start + noteDur);
        osc2.connect(gain2);
        gain2.connect(sfxOutput(ctx2));
        osc2.start(start);
        osc2.stop(start + noteDur + 0.01);
        offset += noteDur;
      }
      return;
    }
    let startFreq = def.freq_start || 440;
    if (def.notes && def.notes.length > 0) {
      startFreq = def.notes[stepIndex % def.notes.length];
      stepIndex += 1;
    } else if (typeof arg === "number") {
      startFreq = arg;
    }
    const endFreq = def.freq_end !== null && def.freq_end !== void 0 ? def.freq_end : startFreq;
    const osc = ctx2.createOscillator();
    const gain = ctx2.createGain();
    osc.type = wave || "square";
    osc.frequency.setValueAtTime(Math.max(1, startFreq), now);
    if (endFreq !== startFreq) {
      if (def.curve === "linear") {
        osc.frequency.linearRampToValueAtTime(Math.max(1, endFreq), now + duration);
      } else {
        osc.frequency.exponentialRampToValueAtTime(Math.max(1, endFreq), now + duration);
      }
    }
    sweepEnvelope(gain.gain, now, duration, volume, def.attack ?? 0);
    osc.connect(gain);
    gain.connect(sfxOutput(ctx2));
    osc.start(now);
    osc.stop(now + duration + 0.01);
  }
  var activeMusicTrackName = null;
  var modeledVoiceTailEnd = 0;
  var musicSchedulerTimer = null;
  var musicMasterGain = null;
  var musicRouting = null;
  var clearFadingMusic;
  var musicVolume = 0.2;
  var musicTempoBpm = 128;
  var musicLoop = true;
  var isMusicPaused = false;
  var MUSIC_LOOKAHEAD = 0.25;
  var musicClock = null;
  var musicPausedBeat = 0;
  var tracksState = {};
  function parseTrackPattern(patternStr) {
    const events = [];
    const clean = patternStr.replace(/^\s*#.*$/gm, "").replace(/\s+#.*$/gm, "");
    const tokens2 = clean.split(/\s+/).filter(Boolean);
    for (let i = 0; i < tokens2.length; i++) {
      const token = tokens2[i];
      if (token === "|") {
        continue;
      }
      let noteToken = token;
      let durationNum = 8;
      if (token.startsWith("[") && token.includes("]")) {
        const closeIdx = token.indexOf("]");
        noteToken = token.slice(1, closeIdx);
        const after = token.slice(closeIdx + 1);
        if (after.startsWith(":")) {
          durationNum = Number(after.slice(1)) || 8;
        }
      } else {
        const parts = token.split(":");
        noteToken = parts[0].trim();
        durationNum = parts.length > 1 ? Number(parts[1].trim()) : 8;
      }
      const beats = durationNum > 0 ? 4 / durationNum : 0.5;
      if (noteToken === "-" || noteToken.toUpperCase() === "R" || noteToken === "_") {
        events.push({ stepId: i, pitch: 0, beats, isRest: true, isDrum: false });
        continue;
      }
      const subNotes = noteToken.split(/[,+]/).map((s) => s.trim()).filter(Boolean);
      const drumNames = ["kick", "snare", "hihat", "crash", "tom"];
      if (subNotes.length > 1) {
        const isAnyDrum = subNotes.some((s) => drumNames.includes(s.toLowerCase()));
        const pitches = subNotes.map((s) => {
          if (drumNames.includes(s.toLowerCase())) return s.toLowerCase();
          return parseNoteToFreq(s);
        });
        events.push({
          stepId: i,
          pitch: pitches[0],
          pitches,
          beats,
          isRest: false,
          isDrum: isAnyDrum
        });
      } else {
        const s = subNotes[0] || noteToken;
        if (drumNames.includes(s.toLowerCase())) {
          events.push({ stepId: i, pitch: s.toLowerCase(), beats, isRest: false, isDrum: true });
        } else {
          events.push({ stepId: i, pitch: parseNoteToFreq(s), beats, isRest: false, isDrum: false });
        }
      }
    }
    return events;
  }
  function playMusic(trackName, startBeat = 0, fadeSeconds = 0) {
    if (!playbackUnlocked) {
      pendingMusic = { track: trackName, beat: startBeat, fade: fadeSeconds };
      return;
    }
    const ctx2 = getAudioContext();
    if (!ctx2) return;
    const key2 = String(trackName || "").trim().toLowerCase();
    if (registeredMusic[key2]?.sampled_voices) {
      prewarmSampledVoices(ctx2, registeredMusic[key2].sampled_voices);
    }
    const def = registeredMusic[key2];
    if (!def) {
      return;
    }
    const fade = Number.isFinite(fadeSeconds) ? Math.min(5, Math.max(0, fadeSeconds)) : 0;
    const outgoing = fade > 0 && musicMasterGain ? { gain: musicMasterGain, routing: musicRouting } : null;
    if (outgoing) {
      musicMasterGain = null;
      musicRouting = null;
    }
    stopMusic();
    activeMusicTrackName = key2;
    musicTempoBpm = def.tempo || 128;
    musicLoop = def.loop_track !== false;
    musicVolume = def.volume !== void 0 ? def.volume : 0.2;
    isMusicPaused = false;
    tracksState = {};
    if (def.lead) {
      tracksState.lead = { events: parseTrackPattern(def.lead), index: 0, nextBeat: 0, instrument: "square" };
    }
    if (def.bass) {
      tracksState.bass = { events: parseTrackPattern(def.bass), index: 0, nextBeat: 0, instrument: "triangle" };
    }
    if (def.drums) {
      tracksState.drums = { events: parseTrackPattern(def.drums), index: 0, nextBeat: 0, instrument: "drums" };
    }
    if (def.tracks) {
      for (const [tName, tVal] of Object.entries(def.tracks)) {
        if (!tVal) continue;
        if (typeof tVal === "string") {
          tracksState[tName] = {
            events: parseTrackPattern(tVal),
            index: 0,
            nextBeat: 0,
            instrument: "sawtooth"
          };
        } else if (typeof tVal === "object" && tVal.notes) {
          tracksState[tName] = {
            events: parseTrackPattern(tVal.notes),
            index: 0,
            nextBeat: 0,
            instrument: tVal.instrument || "sawtooth",
            volume: tVal.volume,
            pan: tVal.pan,
            muted: tVal.muted
          };
        }
      }
    }
    const arrangement = arrangements.get(key2);
    if (arrangement) {
      tracksState = /* @__PURE__ */ Object.create(null);
      for (const [channel, events] of Object.entries(arrangement.tracks)) {
        tracksState[channel] = {
          events,
          index: 0,
          nextBeat: 0,
          instrument: channel === "drums" ? "drums" : channel === "bass" ? "triangle" : "square"
        };
      }
    }
    for (const [channel, instrument] of Object.entries(def.instruments ?? {})) {
      if (Object.prototype.hasOwnProperty.call(tracksState, channel)) tracksState[channel].instrument = instrument;
    }
    const startTime = ctx2.currentTime + 0.05;
    startMusicAtBeat(ctx2, key2, startBeat, startTime, outgoing ? fade : 0);
    if (outgoing) fadeOutMusic(ctx2, outgoing, startTime, fade);
  }
  function musicTiming(track) {
    const def = registeredMusic[track];
    const timeSignature = def?.time_signature || "4/4";
    const beatsPerBar = timeSignature.startsWith("3/") ? 3 : 4;
    const maxTrackBeats = Math.max(0, ...Object.values(tracksState).map(
      (state) => state.events.reduce((sum, event) => sum + event.beats, 0)
    ));
    const appBars = syncPageAudio ? Number(window?.__RuneWeb?.ctx?.()?.app?.state?.bars) : 0;
    const totalBars = appBars > 0 ? appBars : def?.bars || (maxTrackBeats ? Math.ceil(maxTrackBeats / beatsPerBar) : 4);
    return { timeSignature, totalBars, totalBeats: Math.max(maxTrackBeats, totalBars * beatsPerBar) };
  }
  function generateReverbImpulse(ctx2, decay = 1.5, preDelay = 0.01, reverse = false) {
    const sampleRate = ctx2.sampleRate || 44100;
    const length = Math.max(128, Math.floor(sampleRate * Math.max(0.05, Math.min(10, decay))));
    const buffer = ctx2.createBuffer(2, length, sampleRate);
    const left = buffer.getChannelData(0);
    const right = buffer.getChannelData(1);
    const preDelaySamples = Math.floor(sampleRate * Math.max(0, preDelay));
    for (let i = 0; i < length; i++) {
      if (i < preDelaySamples) {
        left[i] = 0;
        right[i] = 0;
      } else {
        const idx = reverse ? length - 1 - i : i - preDelaySamples;
        const progress = idx / (length - preDelaySamples);
        const env = Math.exp(-3.5 * progress);
        left[i] = (Math.random() * 2 - 1) * env;
        right[i] = (Math.random() * 2 - 1) * env;
      }
    }
    return buffer;
  }
  function generateBitcrushCurve(bits = 8, drive = 0) {
    const n = 4096;
    const curve = new Float32Array(n);
    const clampedBits = Math.max(2, Math.min(16, bits));
    const steps = Math.pow(2, clampedBits);
    const driveGain = 1 + Math.max(0, Math.min(5, drive * 4));
    for (let i = 0; i < n; i++) {
      let x = i * 2 / (n - 1) - 1;
      if (drive > 0) {
        x = Math.tanh(x * driveGain);
      }
      if (clampedBits < 16) {
        x = Math.round(x * (steps / 2)) / (steps / 2);
      }
      curve[i] = Math.max(-1, Math.min(1, x));
    }
    return curve;
  }
  function buildMusicEffectsBus(ctx2, def, channels2, destination, timing) {
    const fx = def.effects || {};
    const reverbConfig = fx.reverb || def.reverb;
    const delayConfig = fx.delay || def.delay;
    const filterConfig = fx.filter || def.filter;
    const crushConfig = fx.crush || fx.drive || def.crush;
    const chorusConfig = fx.chorus || def.chorus;
    const trackFx = def.track_effects || fx.tracks || {};
    if (!reverbConfig && !delayConfig && !filterConfig && !crushConfig && !chorusConfig && !Object.keys(trackFx).length) {
      return null;
    }
    const nodesToClean = [];
    const lfoNodes = [];
    let filterPhase;
    const tempoHandlers = [];
    const amountFor = (channel, effect, config) => {
      if (!config) return 0;
      const sends = trackFx[channel];
      const override = sends?.[effect] ?? (effect === "crush" ? sends?.drive : void 0);
      if (override !== void 0) return Math.max(0, Math.min(1, override));
      const selected = config.channels ?? config.tracks ?? fx.channels;
      return !selected || selected.includes(channel) ? 1 : 0;
    };
    const inserts = /* @__PURE__ */ new Map();
    const insertInput = (filtered, crushed) => {
      const key2 = Number(filtered) + Number(crushed) * 2;
      const cached = inserts.get(key2);
      if (cached) return cached;
      const input = ctx2.createGain();
      inserts.set(key2, input);
      nodesToClean.push(input);
      let head = input;
      if (filtered && filterConfig && typeof ctx2.createBiquadFilter === "function") {
        const node = ctx2.createBiquadFilter();
        node.type = filterConfig.type ?? "lowpass";
        const cutoff = filterConfig.cutoff ?? filterConfig.frequency ?? 4e3;
        node.frequency.setValueAtTime(Math.max(20, Math.min(2e4, cutoff)), ctx2.currentTime);
        node.Q.setValueAtTime(Math.max(0.1, filterConfig.q ?? filterConfig.resonance ?? 1), ctx2.currentTime);
        const modulation = filterConfig.lfo;
        const depth = Math.max(0, Math.min(4, modulation?.depth ?? 1));
        if (modulation && depth > 0 && node.detune && typeof ctx2.createOscillator === "function") {
          const lfo = ctx2.createOscillator();
          lfo.type = modulation.wave ?? "sine";
          const synced = filterLfoDivision(modulation.division);
          const start = synced ? timing?.start ?? ctx2.currentTime : ctx2.currentTime;
          const rate = filterLfoRate(modulation, timing?.bpm ?? (def.tempo || 128));
          lfo.frequency.setValueAtTime(rate, start);
          const amount = ctx2.createGain();
          amount.gain.setValueAtTime(depth * 1200, ctx2.currentTime);
          lfo.connect(amount);
          amount.connect(node.detune);
          lfo.start(start);
          filterPhase ?? (filterPhase = (time = ctx2.currentTime) => time < start ? void 0 : (time - start) * rate % 1);
          if (synced) {
            tempoHandlers.push((scheduledUntil, mark) => {
              lfo.frequency.cancelScheduledValues(Math.max(start + 1e-6, scheduledUntil));
              if (mark) lfo.frequency.setValueAtTime(filterLfoRate(modulation, mark.bpm), mark.time);
            });
          }
          lfoNodes.push(lfo);
          nodesToClean.push(amount);
        }
        head.connect(node);
        head = node;
        nodesToClean.push(node);
      }
      if (crushed && crushConfig && typeof ctx2.createWaveShaper === "function") {
        const node = ctx2.createWaveShaper();
        node.curve = generateBitcrushCurve(crushConfig.bits ?? 8, crushConfig.drive ?? 0);
        node.oversample = "none";
        head.connect(node);
        head = node;
        nodesToClean.push(node);
      }
      head.connect(destination);
      return input;
    };
    let delayInput = null;
    if (delayConfig && typeof ctx2.createDelay === "function") {
      delayInput = ctx2.createGain();
      delayInput.gain.setValueAtTime(1, ctx2.currentTime);
      nodesToClean.push(delayInput);
      const dNode = ctx2.createDelay(5);
      const dTime = Math.max(0.01, Math.min(4, delayConfig.time ?? 0.25));
      dNode.delayTime.setValueAtTime(dTime, ctx2.currentTime);
      const dampFilter = ctx2.createBiquadFilter();
      dampFilter.type = "lowpass";
      const dampFreq = delayConfig.damping || delayConfig.filter || 2800;
      dampFilter.frequency.setValueAtTime(dampFreq, ctx2.currentTime);
      const fbGain = ctx2.createGain();
      const fbVal = Math.max(0, Math.min(0.92, delayConfig.feedback ?? 0.35));
      fbGain.gain.setValueAtTime(fbVal, ctx2.currentTime);
      const delayWet = ctx2.createGain();
      const dWetVal = Math.max(0, Math.min(1, delayConfig.wet ?? 0.25));
      delayWet.gain.setValueAtTime(dWetVal, ctx2.currentTime);
      delayInput.connect(dNode);
      dNode.connect(dampFilter);
      dampFilter.connect(fbGain);
      fbGain.connect(dNode);
      dampFilter.connect(delayWet);
      delayWet.connect(destination);
      nodesToClean.push(dNode, dampFilter, fbGain, delayWet);
    }
    let revInput = null;
    if (reverbConfig && typeof ctx2.createConvolver === "function") {
      revInput = ctx2.createGain();
      revInput.gain.setValueAtTime(1, ctx2.currentTime);
      nodesToClean.push(revInput);
      const conv = ctx2.createConvolver();
      conv.buffer = generateReverbImpulse(
        ctx2,
        reverbConfig.decay ?? 1.5,
        reverbConfig.pre_delay ?? 0.01,
        reverbConfig.reverse ?? false
      );
      revInput.connect(conv);
      nodesToClean.push(conv);
      let revOut = conv;
      if (reverbConfig.filter) {
        const rf = ctx2.createBiquadFilter();
        rf.type = "lowpass";
        rf.frequency.setValueAtTime(reverbConfig.filter, ctx2.currentTime);
        conv.connect(rf);
        revOut = rf;
        nodesToClean.push(rf);
      }
      const revWet = ctx2.createGain();
      const wetVal = Math.max(0, Math.min(1, reverbConfig.wet ?? 0.25));
      revWet.gain.setValueAtTime(wetVal, ctx2.currentTime);
      revOut.connect(revWet);
      revWet.connect(destination);
      nodesToClean.push(revWet);
    }
    let chorusInput = null;
    if (chorusConfig && typeof ctx2.createDelay === "function" && typeof ctx2.createOscillator === "function") {
      chorusInput = ctx2.createGain();
      chorusInput.gain.setValueAtTime(1, ctx2.currentTime);
      nodesToClean.push(chorusInput);
      const cd = ctx2.createDelay(0.1);
      const baseDelay = chorusConfig.delay ?? 0.018;
      cd.delayTime.setValueAtTime(baseDelay, ctx2.currentTime);
      const lfo = ctx2.createOscillator();
      lfo.type = "sine";
      const rate = chorusConfig.rate ?? 1.2;
      lfo.frequency.setValueAtTime(rate, ctx2.currentTime);
      const lfoGain = ctx2.createGain();
      const depth = chorusConfig.depth ?? 25e-4;
      lfoGain.gain.setValueAtTime(depth, ctx2.currentTime);
      lfo.connect(lfoGain);
      lfoGain.connect(cd.delayTime);
      lfo.start(ctx2.currentTime);
      lfoNodes.push(lfo);
      const chorusWet = ctx2.createGain();
      const cWetVal = Math.max(0, Math.min(1, chorusConfig.wet ?? 0.3));
      chorusWet.gain.setValueAtTime(cWetVal, ctx2.currentTime);
      chorusInput.connect(cd);
      cd.connect(chorusWet);
      chorusWet.connect(destination);
      nodesToClean.push(cd, lfoGain, chorusWet);
    }
    const masterInput = insertInput(amountFor("", "filter", filterConfig) > 0, amountFor("", "crush", crushConfig) > 0);
    const channelGains = {};
    for (const channel of channels2) {
      const gain = ctx2.createGain();
      gain.connect(insertInput(amountFor(channel, "filter", filterConfig) > 0, amountFor(channel, "crush", crushConfig) > 0));
      nodesToClean.push(gain);
      const sends = [
        { name: "delay", input: delayInput, config: delayConfig },
        { name: "reverb", input: revInput, config: reverbConfig },
        { name: "chorus", input: chorusInput, config: chorusConfig }
      ];
      for (const { name: name2, input, config } of sends) {
        if (!input) continue;
        const amount = amountFor(channel, name2, config);
        if (amount <= 0) continue;
        const send = ctx2.createGain();
        send.gain.setValueAtTime(amount, ctx2.currentTime);
        gain.connect(send);
        send.connect(input);
        nodesToClean.push(send);
      }
      channelGains[channel] = gain;
    }
    const nativeFx = globalThis.__runeAudioEffects;
    if (typeof nativeFx === "function" && (reverbConfig || delayConfig || chorusConfig || crushConfig)) {
      nativeFx(JSON.stringify({
        reverb: reverbConfig ?? null,
        delay: delayConfig ?? null,
        chorus: chorusConfig ?? null,
        crush: crushConfig ?? null
      }));
    }
    const cleanup = () => {
      if (typeof nativeFx === "function") nativeFx("{}");
      for (const lfo of lfoNodes) {
        try {
          lfo.stop();
        } catch {
        }
        try {
          lfo.disconnect();
        } catch {
        }
      }
      for (const n of nodesToClean) {
        try {
          n.disconnect?.();
        } catch {
        }
      }
    };
    return {
      masterInput,
      channelGains,
      lfoNodes,
      filterPhase,
      syncFilterTempo: (until, mark) => tempoHandlers.forEach((update) => update(until, mark)),
      cleanup
    };
  }
  function createMusicRouting(ctx2, destination, channels2) {
    const outputs = Object.fromEntries(channels2.map((channel) => [channel, ctx2.createGain()]));
    const postMix = ctx2.createGain();
    let trackBus = null;
    let masterBus = null;
    let lastTracks;
    let lastMaster;
    function apply(def, start, clock) {
      const timing = { start, bpm: clock.tempoAt(start) };
      const trackKey = JSON.stringify([
        def.effects,
        def.track_effects,
        def.filter,
        def.crush,
        def.delay,
        def.reverb,
        def.chorus
      ]);
      const masterKey = JSON.stringify(def.master_effects ?? null);
      const changes = clock.pendingTempoChanges(start);
      const syncPending = (bus) => {
        for (const mark of changes) bus?.syncFilterTempo?.(mark.time - 1e-6, mark);
      };
      if (masterKey !== lastMaster) {
        const next2 = buildMusicEffectsBus(ctx2, { effects: def.master_effects }, ["master"], destination, timing);
        syncPending(next2);
        postMix.disconnect();
        postMix.connect(next2?.channelGains.master ?? destination);
        masterBus?.cleanup();
        masterBus = next2;
        lastMaster = masterKey;
      }
      if (trackKey !== lastTracks) {
        const next2 = buildMusicEffectsBus(ctx2, def, channels2, postMix, timing);
        syncPending(next2);
        for (const [channel, input] of Object.entries(outputs)) {
          input.disconnect();
          input.connect(next2?.channelGains[channel] ?? postMix);
        }
        trackBus?.cleanup();
        trackBus = next2;
        lastTracks = trackKey;
      }
    }
    return {
      outputs,
      apply,
      syncFilterTempo(until, mark) {
        trackBus?.syncFilterTempo?.(until, mark);
        masterBus?.syncFilterTempo?.(until, mark);
      },
      cleanup() {
        for (const input of Object.values(outputs)) input.disconnect();
        postMix.disconnect();
        trackBus?.cleanup();
        masterBus?.cleanup();
      }
    };
  }
  function startMusicAtBeat(ctx2, trackName, startBeat, startTime = ctx2.currentTime + 0.05, fade = 0) {
    modeledVoiceTailEnd = 0;
    const timing = musicTiming(trackName);
    const beat = Math.max(0, Math.min(timing.totalBeats - 1e-6, Number.isFinite(startBeat) ? startBeat : 0));
    for (const track of Object.values(tracksState)) {
      let onset = 0;
      track.index = track.events.findIndex((event) => {
        if (onset + event.beats > beat) return true;
        onset += event.beats;
        return false;
      });
      if (track.index < 0) track.index = track.events.length;
      track.nextBeat = track.index === track.events.length ? onset : beat;
      track.elapsedInNote = track.index === track.events.length ? 0 : beat - onset;
    }
    musicMasterGain = ctx2.createGain();
    if (fade > 0) {
      musicMasterGain.gain.setValueAtTime(0, startTime);
      musicMasterGain.gain.linearRampToValueAtTime(musicVolume, startTime + fade);
    } else {
      musicMasterGain.gain.setValueAtTime(musicVolume, ctx2.currentTime);
    }
    musicMasterGain.connect(audioOutput(ctx2));
    musicClock = new MusicClock(startTime, musicTempoBpm, beat);
    musicRouting = createMusicRouting(ctx2, musicMasterGain, Object.keys(tracksState));
    musicRouting.apply(registeredMusic[trackName], startTime, musicClock);
    for (const [channel, track] of Object.entries(tracksState)) {
      if (track.muted) musicRouting.outputs[channel].gain.setValueAtTime(0, ctx2.currentTime);
    }
    audioSync.configure({ getAudioContext: () => audioCtx, syncPage: syncPageAudio });
    audioSync.onPlay({ ...timing, track: trackName, tempo: musicTempoBpm, startTime, startBeat: beat, clock: musicClock });
    scheduleMusicTicks();
    musicSchedulerTimer = setInterval(scheduleMusicTicks, 25);
  }
  function stopMusic() {
    pendingMusic = null;
    audioSync.onStop();
    if (musicSchedulerTimer) {
      clearInterval(musicSchedulerTimer);
      musicSchedulerTimer = null;
    }
    activeMusicTrackName = null;
    modeledVoiceTailEnd = 0;
    musicPausedBeat = 0;
    isMusicPaused = false;
    tracksState = {};
    musicClock = null;
    clearFadingMusic?.();
    disconnectMusicGain();
  }
  function fadeOutMusic(ctx2, outgoing, startTime, fade) {
    const gain = outgoing.gain.gain;
    const volume = gain.value;
    gain.cancelScheduledValues(ctx2.currentTime);
    gain.setValueAtTime(volume, startTime);
    const endTime = startTime + fade;
    gain.linearRampToValueAtTime(0, endTime);
    let timer;
    function dispose() {
      clearTimeout(timer);
      outgoing.routing?.cleanup();
      outgoing.gain.disconnect();
      clearFadingMusic = void 0;
    }
    function checkTail() {
      if (ctx2.currentTime >= endTime) dispose();
      else timer = setTimeout(checkTail, Math.max(25, (endTime - ctx2.currentTime) * 1e3));
    }
    timer = setTimeout(checkTail, (endTime - ctx2.currentTime) * 1e3);
    clearFadingMusic = dispose;
  }
  function disconnectMusicGain() {
    musicRouting?.cleanup();
    musicRouting = null;
    if (!musicMasterGain) return;
    musicMasterGain.disconnect();
    musicMasterGain = null;
  }
  function pauseMusic() {
    if (isMusicPaused || !activeMusicTrackName) return;
    musicPausedBeat = audioSync.getSnapshot().currentBeat;
    isMusicPaused = true;
    if (musicSchedulerTimer) {
      clearInterval(musicSchedulerTimer);
      musicSchedulerTimer = null;
    }
    clearFadingMusic?.();
    disconnectMusicGain();
    audioSync.onPause(musicPausedBeat);
  }
  function resumeMusic() {
    const ctx2 = getAudioContext();
    if (!ctx2 || !isMusicPaused || !activeMusicTrackName) return;
    isMusicPaused = false;
    startMusicAtBeat(ctx2, activeMusicTrackName, musicPausedBeat);
  }
  function setMusicTempo(bpm) {
    if (!(bpm > 20 && bpm < 400)) return;
    if (pendingMusic) pendingMusic.tempo = bpm;
    if (bpm === musicTempoBpm) return;
    musicTempoBpm = bpm;
    if (audioCtx && activeMusicTrackName && !isMusicPaused) {
      const scheduledUntil = audioCtx.currentTime + MUSIC_LOOKAHEAD;
      const mark = musicClock?.changeAfter(bpm, scheduledUntil);
      musicRouting?.syncFilterTempo(scheduledUntil, mark);
    }
  }
  function setMusicVolume(vol) {
    musicVolume = Math.max(0, Math.min(1, vol));
    if (musicMasterGain && audioCtx) {
      musicMasterGain.gain.cancelScheduledValues(audioCtx.currentTime);
      musicMasterGain.gain.setValueAtTime(musicVolume, audioCtx.currentTime);
    }
  }
  function setMusicEffects(tracks, master, sends) {
    if (!activeMusicTrackName) return;
    const current = registeredMusic[activeMusicTrackName];
    const definition = {
      ...current,
      effects: tracks,
      master_effects: master,
      track_effects: sends,
      reverb: null,
      delay: null,
      filter: null,
      crush: null,
      chorus: null
    };
    registeredMusic[activeMusicTrackName] = definition;
    if (audioCtx && musicClock) musicRouting?.apply(definition, audioCtx.currentTime, musicClock);
  }
  function setTrackInstrument(channel, instrument, voice) {
    if (Object.prototype.hasOwnProperty.call(tracksState, channel)) {
      if (voice) validateVoice(voice);
      tracksState[channel].instrument = instrument;
      tracksState[channel].voice = voice;
    }
  }
  function setTrackMute(channel, muted) {
    if (tracksState[channel]) {
      tracksState[channel].muted = muted;
      if (audioCtx) musicRouting?.outputs[channel]?.gain.setValueAtTime(muted ? 0 : 1, audioCtx.currentTime);
    }
  }
  function scheduleMusicTicks() {
    const ctx2 = getAudioContext();
    const clock = musicClock;
    if (!ctx2 || !clock || !musicMasterGain || isMusicPaused || !activeMusicTrackName) return;
    const lookaheadWindow = ctx2.currentTime + MUSIC_LOOKAHEAD;
    const { totalBeats: songTotalBeats } = musicTiming(activeMusicTrackName);
    let allFinished = true;
    for (const [trackKey, track] of Object.entries(tracksState)) {
      if (!track || !track.events.length) continue;
      while (true) {
        if (track.index >= track.events.length) {
          if (musicLoop) {
            if (songTotalBeats > 0) {
              const currentIteration = Math.floor((track.nextBeat - 1e-4) / songTotalBeats);
              track.nextBeat = (currentIteration + 1) * songTotalBeats;
            }
            track.index = 0;
          } else {
            break;
          }
        }
        const eventTime = clock.timeAt(track.nextBeat);
        if (eventTime >= lookaheadWindow) break;
        const event = track.events[track.index];
        const remainingBeats = event.beats - (track.elapsedInNote ?? 0);
        const eventDurationSec = clock.timeAt(track.nextBeat + remainingBeats) - eventTime;
        if (!track.muted && !event.isRest && eventTime >= ctx2.currentTime - 0.05) {
          const targetDest = musicRouting?.outputs[trackKey] ?? musicMasterGain;
          scheduleTrackNote(ctx2, trackKey, event, eventTime, eventDurationSec, targetDest, track.instrument, track.voice);
        }
        track.nextBeat += remainingBeats;
        track.elapsedInNote = 0;
        track.index += 1;
      }
      if (track.index < track.events.length || musicLoop) {
        allFinished = false;
      }
    }
    if (allFinished && !musicLoop && ctx2.currentTime >= Math.max(clock.timeAt(songTotalBeats), modeledVoiceTailEnd)) {
      stopMusic();
    }
  }
  function auditionMusicNote(note, instrument, voice, bpm) {
    if (audioMuted) return;
    const event = parseTrackPattern(note)[0];
    if (!event || event.isRest) return;
    const ctx2 = getAudioContext();
    if (!ctx2) return;
    if (voice) validateVoice(voice);
    playTrackNote(ctx2, "", event, ctx2.currentTime, 0.24, audioOutput(ctx2), instrument, voice, bpm);
  }
  function scheduleTrackNote(ctx2, channel, event, time, durationSec, destination, instrumentOverride, voiceOverride) {
    audioSync.enqueueNote({
      channel,
      stepId: event.stepId ?? -1,
      pitch: event.pitch,
      startTime: time,
      endTime: time + durationSec,
      beat: 0,
      bar: 1
    });
    playTrackNote(ctx2, channel, event, time, durationSec, destination, instrumentOverride, voiceOverride);
    if (instrumentOverride?.startsWith("voice:") && activeMusicTrackName) {
      const voice = voiceOverride ?? registeredMusic[activeMusicTrackName]?.voices?.[instrumentOverride.slice(6).toLowerCase()] ?? registeredVoices.get(instrumentOverride.slice(6).toLowerCase());
      if (voice) modeledVoiceTailEnd = Math.max(modeledVoiceTailEnd, time + durationSec + voice.envelope.release + 5e-3);
    } else if (instrumentOverride?.startsWith("sample:") && activeMusicTrackName) {
      const sampled = registeredMusic[activeMusicTrackName]?.sampled_voices?.[instrumentOverride.slice(7).toLowerCase()] ?? registeredSampledVoices.get(instrumentOverride.slice(7).toLowerCase());
      if (sampled) modeledVoiceTailEnd = Math.max(modeledVoiceTailEnd, time + durationSec + sampled.envelope.release + 0.02);
    }
  }
  function playTrackNote(ctx2, channel, event, time, durationSec, destination, instrumentOverride, voiceOverride, bpm = musicClock?.tempoAt(time) ?? musicTempoBpm) {
    const isDrumChannel = channel === "drums" || instrumentOverride === "drums" || event.isDrum;
    const pitchesToPlay = event.pitches && event.pitches.length > 0 ? event.pitches : [event.pitch];
    const chordGainMultiplier = 1 / Math.sqrt(Math.max(1, pitchesToPlay.length));
    for (const p of pitchesToPlay) {
      if (isDrumChannel || typeof p === "string") {
        const drumType = String(p).toLowerCase();
        if (drumType === "kick") {
          const osc2 = ctx2.createOscillator();
          const gain2 = ctx2.createGain();
          osc2.type = "sine";
          osc2.frequency.setValueAtTime(130, time);
          osc2.frequency.exponentialRampToValueAtTime(32, time + Math.min(durationSec, 0.08));
          gain2.gain.setValueAtTime(0.4 * chordGainMultiplier, time);
          gain2.gain.exponentialRampToValueAtTime(1e-3, time + Math.min(durationSec, 0.08));
          osc2.connect(gain2);
          gain2.connect(destination);
          osc2.start(time);
          osc2.stop(time + Math.min(durationSec, 0.09));
        } else if (drumType === "snare") {
          playNoiseBurstToDestination(ctx2, time, Math.min(durationSec, 0.09), 1600, 300, 0.3 * chordGainMultiplier, destination, "bandpass");
        } else if (drumType === "hihat") {
          playNoiseBurstToDestination(ctx2, time, Math.min(durationSec, 0.04), 7e3, 5e3, 0.15 * chordGainMultiplier, destination, "highpass");
        } else if (drumType === "crash") {
          playNoiseBurstToDestination(ctx2, time, Math.min(durationSec, 0.25), 5e3, 1e3, 0.2 * chordGainMultiplier, destination, "bandpass");
        } else if (drumType === "tom") {
          const osc2 = ctx2.createOscillator();
          const gain2 = ctx2.createGain();
          osc2.type = "triangle";
          osc2.frequency.setValueAtTime(220, time);
          osc2.frequency.exponentialRampToValueAtTime(70, time + Math.min(durationSec, 0.12));
          gain2.gain.setValueAtTime(0.35 * chordGainMultiplier, time);
          gain2.gain.exponentialRampToValueAtTime(1e-3, time + Math.min(durationSec, 0.12));
          osc2.connect(gain2);
          gain2.connect(destination);
          osc2.start(time);
          osc2.stop(time + Math.min(durationSec, 0.13));
        }
        continue;
      }
      const freq = typeof p === "number" ? p : parseNoteToFreq(p);
      if (freq <= 0) continue;
      const inst = instrumentOverride || (channel === "bass" ? "triangle" : "square");
      if (inst.startsWith("voice:")) {
        const name2 = inst.slice(6).toLowerCase();
        const voice = voiceOverride ?? (activeMusicTrackName ? registeredMusic[activeMusicTrackName]?.voices?.[name2] : void 0) ?? registeredVoices.get(name2);
        if (!voice) throw new Error(`Unknown music voice: ${name2}`);
        playModeledVoice(ctx2, voice, freq, time, durationSec, destination, chordGainMultiplier, bpm);
        continue;
      }
      if (inst.startsWith("sample:")) {
        const name2 = inst.slice(7).toLowerCase();
        const sampled = (activeMusicTrackName ? registeredMusic[activeMusicTrackName]?.sampled_voices?.[name2] : void 0) ?? registeredSampledVoices.get(name2);
        if (!sampled) throw new Error(`Unknown sampled voice: ${name2}`);
        playSampledVoice(ctx2, sampled, freq, time, durationSec, destination, chordGainMultiplier, bpm);
        continue;
      }
      const osc = ctx2.createOscillator();
      const gain = ctx2.createGain();
      if (inst === "brass" || inst === "strings" || inst === "bell") {
        const isBell = inst === "bell";
        const isStrings = inst === "strings";
        const length = Math.max(0.06, durationSec * (isBell ? 1.25 : 1));
        const attack = Math.min(length * 0.25, isStrings ? 0.06 : 0.018);
        osc.type = inst === "brass" ? "sawtooth" : isStrings ? "triangle" : "sine";
        osc.frequency.setValueAtTime(freq, time);
        const peak = (isStrings ? 0.13 : 0.23) * chordGainMultiplier;
        gain.gain.setValueAtTime(1e-3, time);
        gain.gain.linearRampToValueAtTime(peak, time + attack);
        if (isBell) {
          gain.gain.exponentialRampToValueAtTime(1e-3, time + length);
        } else {
          const sustainLevel = peak * 0.82;
          const releaseTime = Math.min(0.04, durationSec * 0.08);
          const sustainEnd = time + Math.max(attack, durationSec - releaseTime);
          gain.gain.linearRampToValueAtTime(sustainLevel, time + attack + 0.04);
          gain.gain.setValueAtTime(sustainLevel, sustainEnd);
          gain.gain.exponentialRampToValueAtTime(1e-3, time + durationSec);
        }
        const filter2 = ctx2.createBiquadFilter();
        filter2.type = "lowpass";
        filter2.frequency.setValueAtTime(Math.min(9e3, freq * (inst === "brass" ? 5 : 3)), time);
        osc.connect(filter2);
        filter2.connect(gain);
        gain.connect(destination);
        osc.start(time);
        osc.stop(time + (isBell ? length : durationSec) + 0.015);
      } else if (inst === "sawtooth" || inst === "synth") {
        osc.type = "sawtooth";
        osc.frequency.setValueAtTime(freq, time);
        const releaseTime = Math.min(0.035, durationSec * 0.08);
        const sustainEnd = time + Math.max(0.02, durationSec - releaseTime);
        const peak = 0.18 * chordGainMultiplier;
        gain.gain.setValueAtTime(peak, time);
        if (sustainEnd > time + 0.04) {
          gain.gain.setValueAtTime(peak * 0.85, sustainEnd);
        }
        gain.gain.exponentialRampToValueAtTime(2e-3, time + durationSec);
        osc.connect(gain);
        gain.connect(destination);
        osc.start(time);
        osc.stop(time + durationSec + 0.01);
      } else if (inst === "triangle" || inst === "bass") {
        osc.type = "triangle";
        osc.frequency.setValueAtTime(freq, time);
        const noteSoundLen = durationSec * 0.9;
        const peak = 0.28 * chordGainMultiplier;
        gain.gain.setValueAtTime(peak, time);
        const sustainEnd = time + durationSec * 0.82;
        if (sustainEnd > time + 0.04) {
          gain.gain.setValueAtTime(peak * 0.9, sustainEnd);
        }
        gain.gain.exponentialRampToValueAtTime(3e-3, time + noteSoundLen);
        osc.connect(gain);
        gain.connect(destination);
        osc.start(time);
        osc.stop(time + noteSoundLen + 0.01);
      } else if (inst === "sine") {
        osc.type = "sine";
        osc.frequency.setValueAtTime(freq, time);
        const releaseTime = Math.min(0.03, durationSec * 0.08);
        const sustainEnd = time + Math.max(0.02, durationSec - releaseTime);
        const peak = 0.25 * chordGainMultiplier;
        gain.gain.setValueAtTime(peak, time);
        if (sustainEnd > time + 0.04) {
          gain.gain.setValueAtTime(peak * 0.9, sustainEnd);
        }
        gain.gain.exponentialRampToValueAtTime(2e-3, time + durationSec);
        osc.connect(gain);
        gain.connect(destination);
        osc.start(time);
        osc.stop(time + durationSec + 0.01);
      } else if (inst === "pluck") {
        osc.type = "triangle";
        osc.frequency.setValueAtTime(freq, time);
        const noteSoundLen = Math.min(durationSec * 0.85, 0.45);
        gain.gain.setValueAtTime(0.3 * chordGainMultiplier, time);
        gain.gain.exponentialRampToValueAtTime(1e-3, time + noteSoundLen);
        osc.connect(gain);
        gain.connect(destination);
        osc.start(time);
        osc.stop(time + noteSoundLen + 0.01);
      } else {
        osc.type = "square";
        osc.frequency.setValueAtTime(freq, time);
        const releaseTime = Math.min(0.03, durationSec * 0.08);
        const sustainEnd = time + Math.max(0.02, durationSec - releaseTime);
        const peak = 0.2 * chordGainMultiplier;
        gain.gain.setValueAtTime(peak, time);
        if (sustainEnd > time + 0.04) {
          gain.gain.setValueAtTime(peak * 0.85, sustainEnd);
        }
        gain.gain.exponentialRampToValueAtTime(2e-3, time + durationSec);
        osc.connect(gain);
        gain.connect(destination);
        osc.start(time);
        osc.stop(time + durationSec + 0.01);
      }
    }
  }
  function playNoiseBurstToDestination(ctx2, now, duration, filterStart, filterEnd, volume, destination, filterType = "lowpass") {
    const bufferSize = Math.max(1, Math.floor(ctx2.sampleRate * duration));
    const buffer = ctx2.createBuffer(1, bufferSize, ctx2.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < bufferSize; i += 1) {
      data[i] = Math.random() * 2 - 1;
    }
    const noise3 = ctx2.createBufferSource();
    noise3.buffer = buffer;
    const filter2 = ctx2.createBiquadFilter();
    filter2.type = filterType;
    filter2.frequency.setValueAtTime(Math.max(20, filterStart), now);
    filter2.frequency.exponentialRampToValueAtTime(Math.max(20, filterEnd), now + duration);
    const gain = ctx2.createGain();
    gain.gain.setValueAtTime(volume, now);
    gain.gain.exponentialRampToValueAtTime(1e-3, now + duration);
    noise3.connect(filter2);
    filter2.connect(gain);
    gain.connect(destination);
    noise3.start(now);
    noise3.stop(now + duration + 0.01);
  }

  // src/partitions.ts
  var PartitionManager = class {
    constructor(manifest) {
      this.descriptors = /* @__PURE__ */ new Map();
      this.statuses = /* @__PURE__ */ new Map();
      this.errors = /* @__PURE__ */ new Map();
      this.ownership = /* @__PURE__ */ new Map();
      this.pending = /* @__PURE__ */ new Map();
      this.loadedData = /* @__PURE__ */ new Map();
      if (manifest) {
        for (const [key2, desc] of Object.entries(manifest)) {
          const name2 = desc.name || key2;
          this.descriptors.set(name2, {
            name: name2,
            kind: desc.kind ?? "partition",
            url: desc.url,
            preload: Boolean(desc.preload),
            label: desc.label || name2,
            assets: desc.assets
          });
          this.statuses.set(name2, "unloaded");
          this.errors.set(name2, null);
        }
      }
    }
    setHooks(hooks) {
      this.hooks = hooks;
    }
    list() {
      return Array.from(this.descriptors.keys());
    }
    active() {
      const out = [];
      for (const [name2, st] of this.statuses) {
        if (st === "loaded") out.push(name2);
      }
      return out;
    }
    status(name2) {
      return this.statuses.get(name2) ?? "unloaded";
    }
    isLoaded(name2) {
      return this.statuses.get(name2) === "loaded";
    }
    isLoading(name2) {
      return this.statuses.get(name2) === "loading";
    }
    error(name2) {
      return this.errors.get(name2) ?? null;
    }
    label(name2) {
      return this.descriptors.get(name2)?.label ?? name2;
    }
    data(name2) {
      return this.loadedData.get(name2) ?? null;
    }
    snapshot() {
      const out = {};
      for (const [name2, desc] of this.descriptors) {
        out[name2] = {
          status: this.statuses.get(name2) ?? "unloaded",
          label: desc.label ?? name2,
          error: this.errors.get(name2) ?? null
        };
      }
      return out;
    }
    load(name2, onReady, onError) {
      const context = ctx();
      const desc = this.descriptors.get(name2);
      if (!desc) {
        const msg = `Unknown partition '${name2}'`;
        this.statuses.set(name2, "error");
        this.errors.set(name2, msg);
        if (onError) context.app.invokeAction(onError, [name2, msg]);
        return;
      }
      const current = this.statuses.get(name2);
      if (current === "loaded") {
        if (onReady) context.app.invokeAction(onReady, [name2]);
        return;
      }
      const callbacks = this.pending.get(name2) ?? [];
      if (onReady || onError) {
        callbacks.push({ onReady, onError });
        this.pending.set(name2, callbacks);
      }
      if (current === "loading") {
        return;
      }
      this.statuses.set(name2, "loading");
      this.errors.set(name2, null);
      this.bumpVersion(context);
      context.app.render();
      const hostLoader = globalThis.__RuneLoadPartition;
      if (typeof hostLoader === "function") {
        try {
          const raw = hostLoader(name2);
          const res = typeof raw === "string" ? JSON.parse(raw) : raw;
          if (res && res.ok && res.partial) {
            this.completeLoad(context, name2, res.partial);
          } else {
            this.failLoad(context, name2, String(res?.error || `Failed to load partition '${name2}'`));
          }
        } catch (err) {
          this.failLoad(context, name2, String(err?.message ?? err));
        }
        return;
      }
      if (desc.kind === "lazy_image_loader" && Array.isArray(desc.assets) && desc.assets.length > 0) {
        if (typeof Image !== "function") {
          this.failLoad(context, name2, `No image loader available for partial '${name2}'`);
          return;
        }
        const loadOne = (asset) => new Promise((resolve2, reject) => {
          const url2 = hostedUrl(asset.url);
          const img = new Image();
          let settled = false;
          const finishOk = () => {
            if (settled) return;
            settled = true;
            resolve2({ asset, img, url: url2 });
          };
          const finishErr = () => {
            if (settled) return;
            settled = true;
            reject(new Error(`Failed to load image '${asset.key}' from ${url2}`));
          };
          img.onload = () => {
            if (typeof img.decode === "function") {
              img.decode().then(finishOk, finishOk);
            } else {
              finishOk();
            }
          };
          img.onerror = finishErr;
          img.src = url2;
          if (img.complete && img.naturalWidth > 0) {
            if (typeof img.decode === "function") {
              img.decode().then(finishOk, finishOk);
            } else {
              finishOk();
            }
          }
        });
        Promise.all(desc.assets.map(loadOne)).then((loaded) => {
          const sprites = {};
          const atlases = {};
          for (const { asset, img, url: url2 } of loaded) {
            const w = img.naturalWidth || img.width || 0;
            const h = img.naturalHeight || img.height || 0;
            if (asset.section === "Atlas") {
              atlases[asset.key] = {
                width: w,
                height: h,
                cell: asset.cell ?? null,
                url: url2,
                image: img
              };
            } else {
              const region = asset.region ?? [0, 0, w, h];
              const origin = asset.origin ?? [region[2] / 2, region[3] / 2];
              sprites[asset.key] = {
                type: "png",
                url: url2,
                image: img,
                region,
                width: region[2],
                height: region[3],
                origin
              };
            }
          }
          withContext(context, () => {
            this.completeLoad(context, name2, {
              name: desc.name,
              label: desc.label,
              sprites,
              atlases
            });
          });
        }).catch((err) => {
          withContext(context, () => {
            const msg = err instanceof Error ? err.message : String(err);
            this.failLoad(context, name2, msg);
          });
        });
        return;
      }
      if (typeof fetch !== "function") {
        this.failLoad(context, name2, `No partition loader available for '${name2}'`);
        return;
      }
      const url = hostedUrl(desc.url);
      fetch(url).then((res) => {
        if (!res.ok) {
          throw new Error(`HTTP ${res.status} loading partition '${name2}' from ${url}`);
        }
        return res.json();
      }).then((partial) => {
        withContext(context, () => {
          this.completeLoad(context, name2, partial);
        });
      }).catch((err) => {
        withContext(context, () => {
          const msg = err instanceof Error ? err.message : String(err);
          this.failLoad(context, name2, msg);
        });
      });
    }
    unload(name2) {
      const context = ctx();
      const ledger = this.ownership.get(name2);
      if (!ledger || this.statuses.get(name2) !== "loaded") {
        return false;
      }
      for (const [actionName, prev] of ledger.previousActions) {
        if (prev === void 0) {
          delete context.actionDefinitions[actionName];
        } else {
          context.actionDefinitions[actionName] = prev;
        }
      }
      if (context.compiledActions) {
        for (const [actionName, prev] of ledger.previousCompiledActions) {
          if (prev === void 0) {
            delete context.compiledActions[actionName];
          } else {
            context.compiledActions[actionName] = prev;
          }
        }
      }
      for (const [helperName, prev] of ledger.previousHelpers) {
        if (prev === void 0) {
          delete context.helperDefinitions[helperName];
        } else {
          context.helperDefinitions[helperName] = prev;
        }
      }
      for (const [derivedName, prev] of ledger.previousDerived) {
        if (prev === void 0) {
          delete context.derivedDefinitions[derivedName];
        } else {
          context.derivedDefinitions[derivedName] = prev;
        }
      }
      if (context.computedDefinitions && ledger.addedComputed.length > 0) {
        const toRemove = new Set(ledger.addedComputed);
        context.computedDefinitions = context.computedDefinitions.filter((c) => !toRemove.has(c));
      }
      if (context.watcherDefinitions && ledger.addedWatchers.length > 0) {
        const toRemove = new Set(ledger.addedWatchers);
        context.watcherDefinitions = context.watcherDefinitions.filter((w) => !toRemove.has(w));
      }
      for (const key2 of ledger.addedStateKeys) {
        delete context.app.state[key2];
      }
      if (ledger.addedSounds.length > 0) {
        unregisterSounds(ledger.addedSounds);
      }
      if (ledger.addedMusic.length > 0) {
        unregisterMusic(ledger.addedMusic);
      }
      if (ledger.addedMaps.length > 0 && globalThis.__RuneSpatialMaps) {
        for (const mapName of ledger.addedMaps) {
          delete globalThis.__RuneSpatialMaps[mapName];
        }
      }
      if (ledger.addedSideMaps.length > 0 && globalThis.__RuneSideMaps) {
        for (const mapName of ledger.addedSideMaps) {
          delete globalThis.__RuneSideMaps[mapName];
        }
      }
      if (ledger.styleElementId && typeof document !== "undefined") {
        const el = document.getElementById(ledger.styleElementId);
        el?.remove();
      }
      this.hooks?.onUnload?.(name2, ledger.assets);
      this.ownership.delete(name2);
      this.loadedData.delete(name2);
      this.statuses.set(name2, "unloaded");
      this.errors.set(name2, null);
      this.bumpVersion(context);
      context.app.render();
      return true;
    }
    preloadDeclared() {
      if (typeof window === "undefined" || typeof fetch !== "function" && typeof Image !== "function") {
        return;
      }
      const context = ctx();
      const toPreload = Array.from(this.descriptors.values()).filter(
        (d) => d.preload && this.statuses.get(d.name) === "unloaded"
      );
      if (toPreload.length === 0) return;
      const run = () => {
        withContext(context, () => {
          for (const desc of toPreload) {
            if (this.statuses.get(desc.name) === "unloaded") {
              this.load(desc.name);
            }
          }
        });
      };
      if ("requestIdleCallback" in window) {
        window.requestIdleCallback(run, { timeout: 2e3 });
      } else {
        setTimeout(run, 300);
      }
    }
    completeLoad(context, name2, partial) {
      if (this.statuses.get(name2) !== "loading") return;
      const ledger = {
        addedStateKeys: [],
        previousActions: /* @__PURE__ */ new Map(),
        previousCompiledActions: /* @__PURE__ */ new Map(),
        previousHelpers: /* @__PURE__ */ new Map(),
        previousDerived: /* @__PURE__ */ new Map(),
        addedComputed: [],
        addedWatchers: [],
        addedSounds: [],
        addedMusic: [],
        addedMaps: [],
        addedSideMaps: [],
        assets: {
          sprites: Object.keys(partial.sprites || {}),
          atlases: Object.keys(partial.atlases || {}),
          animations: Object.keys(partial.animations || {}),
          cutscenes: Object.keys(partial.cutscenes || {})
        },
        styleElementId: null
      };
      if (partial.state) {
        const stateObj = context.app.state;
        for (const [k, v] of Object.entries(partial.state)) {
          if (!Object.prototype.hasOwnProperty.call(stateObj, k)) {
            stateObj[k] = JSON.parse(JSON.stringify(v));
            ledger.addedStateKeys.push(k);
          }
        }
      }
      if (partial.actions) {
        for (const [actionName, def] of Object.entries(partial.actions)) {
          ledger.previousActions.set(actionName, context.actionDefinitions[actionName]);
          context.actionDefinitions[actionName] = def;
          if (context.compiledActions && Object.prototype.hasOwnProperty.call(context.compiledActions, actionName)) {
            ledger.previousCompiledActions.set(actionName, context.compiledActions[actionName]);
            delete context.compiledActions[actionName];
          }
        }
      }
      if (partial.helpers) {
        for (const [helperName, def] of Object.entries(partial.helpers)) {
          ledger.previousHelpers.set(helperName, context.helperDefinitions[helperName]);
          context.helperDefinitions[helperName] = def;
        }
      }
      if (partial.derived) {
        for (const [derivedName, def] of Object.entries(partial.derived)) {
          ledger.previousDerived.set(derivedName, context.derivedDefinitions[derivedName]);
          context.derivedDefinitions[derivedName] = def;
        }
      }
      if (partial.computed && partial.computed.length > 0) {
        if (!context.computedDefinitions) context.computedDefinitions = [];
        for (const comp of partial.computed) {
          context.computedDefinitions.push(comp);
          ledger.addedComputed.push(comp);
        }
      }
      if (partial.watchers && partial.watchers.length > 0) {
        if (!context.watcherDefinitions) context.watcherDefinitions = [];
        for (const w of partial.watchers) {
          context.watcherDefinitions.push(w);
          ledger.addedWatchers.push(w);
        }
      }
      if (partial.sounds && Object.keys(partial.sounds).length > 0) {
        registerSounds(partial.sounds);
        ledger.addedSounds.push(...Object.keys(partial.sounds));
      }
      if (partial.music && Object.keys(partial.music).length > 0) {
        registerMusic(partial.music);
        ledger.addedMusic.push(...Object.keys(partial.music));
      }
      if (partial.maps && Object.keys(partial.maps).length > 0) {
        const store = globalThis.__RuneSpatialMaps || (globalThis.__RuneSpatialMaps = {});
        for (const [mapName, mapVal] of Object.entries(partial.maps)) {
          store[mapName] = mapVal;
          ledger.addedMaps.push(mapName);
        }
      }
      if (partial.sideMaps && Object.keys(partial.sideMaps).length > 0) {
        const store = globalThis.__RuneSideMaps || (globalThis.__RuneSideMaps = {});
        for (const [mapName, mapVal] of Object.entries(partial.sideMaps)) {
          store[mapName] = mapVal;
          ledger.addedSideMaps.push(mapName);
        }
      }
      if (partial.styles && partial.styles.trim() && typeof document !== "undefined" && document.head) {
        const styleId = `rune-partition-style-${name2.replace(/[^a-zA-Z0-9_-]/g, "_")}`;
        let el = document.getElementById(styleId);
        if (!el) {
          el = document.createElement("style");
          el.id = styleId;
          el.setAttribute("data-rune-partition", name2);
          document.head.appendChild(el);
        }
        el.textContent = partial.styles;
        ledger.styleElementId = styleId;
      }
      if (partial.data) {
        this.loadedData.set(name2, partial.data);
      }
      this.hooks?.onLoad?.(name2, partial);
      this.ownership.set(name2, ledger);
      this.statuses.set(name2, "loaded");
      this.errors.set(name2, null);
      this.bumpVersion(context);
      const callbacks = this.pending.get(name2) ?? [];
      this.pending.delete(name2);
      for (const cb of callbacks) {
        if (cb.onReady) {
          context.app.invokeAction(cb.onReady, [name2]);
        }
      }
      context.app.render();
    }
    failLoad(context, name2, message) {
      this.statuses.set(name2, "error");
      this.errors.set(name2, message);
      this.bumpVersion(context);
      const callbacks = this.pending.get(name2) ?? [];
      this.pending.delete(name2);
      for (const cb of callbacks) {
        if (cb.onError) {
          context.app.invokeAction(cb.onError, [name2, message]);
        }
      }
      context.app.render();
    }
    bumpVersion(context) {
      context.stateVersion = (context.stateVersion || 0) + 1;
    }
  };
  function partitionManager() {
    const context = ctx();
    if (!context.partitionManager) {
      context.partitionManager = new PartitionManager();
    }
    return context.partitionManager;
  }

  // src/pixel3d/math.ts
  var ANGLE_UNITS = 4096;
  var DEG_TO_INDEX = ANGLE_UNITS / 360;
  var RAD_TO_INDEX = ANGLE_UNITS / (Math.PI * 2);
  var SIN_TABLE = new Float64Array(ANGLE_UNITS);
  var COS_TABLE = new Float64Array(ANGLE_UNITS);
  for (let i = 0; i < ANGLE_UNITS; i++) {
    const rad = i * 2 * Math.PI / ANGLE_UNITS;
    SIN_TABLE[i] = Math.sin(rad);
    COS_TABLE[i] = Math.cos(rad);
  }
  function degToIndex(degrees) {
    const raw = Math.round(degrees * DEG_TO_INDEX) % ANGLE_UNITS;
    return raw < 0 ? raw + ANGLE_UNITS : raw;
  }
  function fastSin(degrees) {
    return SIN_TABLE[degToIndex(degrees)];
  }
  function fastCos(degrees) {
    return COS_TABLE[degToIndex(degrees)];
  }

  // src/pixel3d/spatial.ts
  var activeMap = null;
  function setActiveMap(map) {
    activeMap = map;
    if (typeof globalThis !== "undefined") {
      globalThis.__RuneSpatialMap = map;
    }
  }
  function getActiveMap() {
    return activeMap || (typeof globalThis !== "undefined" ? globalThis.__RuneSpatialMap : null) || null;
  }
  function isWallAt(x, y, map = getActiveMap()) {
    const m = map || getActiveMap();
    if (!m) return false;
    const mx = Math.floor(x);
    const my = Math.floor(y);
    if (mx < 0 || mx >= m.width || my < 0 || my >= m.height) return true;
    const cell = m.grid[my * m.width + mx];
    if (cell === 0) return false;
    if (m.doors && m.doors[cell]) {
      return m.doors[cell].open < 0.8;
    }
    return true;
  }
  function collidesWithWall(x, y, radius, map) {
    const minX = Math.floor(x - radius);
    const maxX = Math.floor(x + radius);
    const minY = Math.floor(y - radius);
    const maxY = Math.floor(y + radius);
    for (let my = minY; my <= maxY; my++) {
      for (let mx = minX; mx <= maxX; mx++) {
        if (mx < 0 || mx >= map.width || my < 0 || my >= map.height) {
          return true;
        }
        const cell = map.grid[my * map.width + mx];
        let isWall = cell !== 0;
        if (cell !== 0 && map.doors && map.doors[cell]) {
          isWall = map.doors[cell].open < 0.8;
        }
        if (isWall) {
          const cx = Math.max(mx, Math.min(mx + 1, x));
          const cy = Math.max(my, Math.min(my + 1, y));
          const distX = x - cx;
          const distY = y - cy;
          const r = radius - 1e-3;
          if (distX * distX + distY * distY < r * r) {
            return true;
          }
        }
      }
    }
    return false;
  }
  function slide(px, py, dx, dy, radius = 0.25, map = getActiveMap()) {
    if (Number.isNaN(px) || Number.isNaN(py) || Number.isNaN(dx) || Number.isNaN(dy)) {
      return { x: px, y: py };
    }
    const effectiveMap = map || getActiveMap();
    if (!effectiveMap) return { x: px + dx, y: py + dy };
    let newX = px;
    let newY = py;
    if (dx !== 0) {
      const tryX = px + dx;
      if (!collidesWithWall(tryX, py, radius, effectiveMap)) {
        newX = tryX;
      }
    }
    if (dy !== 0) {
      const tryY = py + dy;
      if (!collidesWithWall(newX, tryY, radius, effectiveMap)) {
        newY = tryY;
      } else if (newX !== px && !collidesWithWall(px, tryY, radius, effectiveMap)) {
        newY = tryY;
        newX = px;
      }
    }
    return { x: newX, y: newY };
  }
  function sees(ax, ay, bx, by, map = getActiveMap()) {
    const m = map || getActiveMap();
    if (!m) return true;
    const dx = bx - ax;
    const dy = by - ay;
    const dist = Math.sqrt(dx * dx + dy * dy);
    if (dist < 1e-3) return true;
    const steps = Math.max(2, Math.ceil(dist * 8));
    for (let i = 1; i < steps; i++) {
      const t = i / steps;
      const x = ax + dx * t;
      const y = ay + dy * t;
      if (isWallAt(x, y, m)) return false;
    }
    return true;
  }
  function mapSpawn(name2) {
    const map = globalThis.__RuneSpatialMaps?.[name2];
    if (!map?.spawn) throw new Error(`Map ${name2} has no spawn`);
    return { ...map.spawn };
  }

  // src/pixel3d/sky.ts
  function noise(x, y, seed) {
    let n = x * 374761393 + y * 668265263 + seed >>> 0;
    n = Math.imul(n ^ n >>> 13, 1274126177) >>> 0;
    return ((n ^ n >>> 16) >>> 0) / 4294967295;
  }
  function mix(a, b, t) {
    let color = 4278190080;
    for (const shift of [0, 8, 16]) {
      color |= Math.floor((a >>> shift & 255) * (1 - t) + (b >>> shift & 255) * t) << shift;
    }
    return color >>> 0;
  }
  function cloudDensity(u, v, seed, wrap = 63) {
    const x = Math.floor(u), y = Math.floor(v);
    const fx = u - x, fy = v - y;
    const sx = fx * fx * (3 - 2 * fx), sy = fy * fy * (3 - 2 * fy);
    const left = x & wrap, right = x + 1 & wrap;
    const a = noise(left, y, seed) * (1 - sx) + noise(right, y, seed) * sx;
    const b = noise(left, y + 1, seed) * (1 - sx) + noise(right, y + 1, seed) * sx;
    return Math.max(0, Math.min(1, (a * (1 - sy) + b * sy - 0.5) * 4));
  }
  function skyPixel(sky, longitude, altitude, time) {
    const u = longitude / (2 * Math.PI) * 64;
    const drift = time * sky.speed;
    if (altitude < 0 && sky.below !== void 0) {
      const depth = -altitude;
      const gradient = mix(sky.horizon, sky.below, Math.floor(Math.sqrt(depth) * 32) / 32);
      const far = cloudDensity(u + drift * 0.35, depth * 23, sky.seed);
      const near = cloudDensity(u / 2 + drift, depth * 14 + 13, sky.seed + 719, 31);
      return mix(gradient, sky.cloud, (far * 0.18 + near * 0.42) * Math.min(1, depth * 7));
    }
    if (altitude <= 0) return (4278190080 | sky.horizon) >>> 0;
    const wave = sky.cloud_wave ? sky.cloud_wave * Math.sin(longitude * 3 + time * 0.35) : 0;
    const density = cloudDensity(((u + drift) % 64 + 64) % 64, altitude * 12 + wave, sky.seed);
    const band = Math.floor(altitude * 16) / 16;
    const fade = Math.min(1, altitude * 5);
    const base = mix(mix(sky.horizon, sky.zenith, band), sky.cloud, density * fade);
    return sky.cloud_glow ? mix(base, 4294967295, sky.cloud_glow * density * density * fade * 0.5) : base;
  }

  // src/pixel3d/chunks.ts
  var MAX_WORLD_AXIS = 4096;
  var MAX_WORLD_DEPTH = 256;
  var MAX_RESIDENT_CHUNKS = 16384;
  var MAX_RENDER_MIRROR_CELLS = 131072;
  var ChunkStore = class {
    constructor(world, imported = {}) {
      this.world = world;
      this.raw = /* @__PURE__ */ new Map();
      this.populations = /* @__PURE__ */ new Map();
      this.revision = 0;
      this.proxies = /* @__PURE__ */ new Map();
      this.dimensions = [world.width, world.height, world.depth];
      this.cw = Math.ceil(world.width / 4);
      this.ch = Math.ceil(world.height / 4);
      this.cd = Math.ceil(world.depth / 4);
      this.occupied = this.cw * this.ch * this.cd <= 65536 ? new Uint8Array(this.cw * this.ch * this.cd) : /* @__PURE__ */ Object.create(null);
      this.materialCount = world.materials.length;
      this.publicChunks = new Proxy(/* @__PURE__ */ Object.create(null), {
        get: (_t, key2) => key2 === "toJSON" ? () => Object.fromEntries(this.raw) : typeof key2 === "string" && /^\d+$/.test(key2) ? this.proxies.get(Number(key2)) : void 0,
        ownKeys: () => [...this.raw.keys()].map(String),
        getOwnPropertyDescriptor: (_t, key2) => this.raw.has(Number(key2)) ? { enumerable: true, configurable: true } : void 0,
        set: (_t, key2, value) => {
          this.replace(Number(key2), value);
          return true;
        },
        deleteProperty: (_t, key2) => {
          this.remove(Number(key2));
          return true;
        },
        defineProperty: () => {
          throw new Error("Chunk descriptors cannot be redefined");
        }
      });
      const volume = world.width * world.height * world.depth;
      const target = [];
      target.length = volume;
      this.cells = new Proxy(target, {
        get: (t, key2, receiver) => key2 === "length" ? volume : typeof key2 === "string" && /^\d+$/.test(key2) ? this.readFlat(Number(key2)) : Reflect.get(t, key2, receiver),
        set: (_t, key2, value) => {
          if (typeof key2 !== "string" || !/^\d+$/.test(key2)) throw new Error("Chunked cells have a fixed length; write a cell index");
          this.writeFlat(Number(key2), value);
          return true;
        },
        has: (t, key2) => typeof key2 === "string" && /^\d+$/.test(key2) ? Number(key2) < volume : Reflect.has(t, key2),
        deleteProperty: (_t, key2) => {
          this.writeFlat(Number(key2), 0);
          return true;
        },
        defineProperty: () => {
          throw new Error("Chunked cells cannot be redefined");
        }
      });
      const entries = Object.entries(imported);
      if (entries.length > MAX_RESIDENT_CHUNKS) throw new Error("Chunked world exceeds resident chunk budget");
      for (const [key2, values] of entries) this.replace(Number(key2), values);
    }
    /** Bounded render accelerator; large worlds retain sparse lookup. */
    prepareRenderCells() {
      const volume = this.world.width * this.world.height * this.world.depth;
      if (this.renderCells || volume > MAX_RENDER_MIRROR_CELLS) return;
      this.renderCells = new Uint16Array(volume);
      for (const [id, values] of this.raw) this.mirror(id, values);
    }
    mirror(id, values) {
      if (!this.renderCells) return;
      const bx = id % this.cw * 4, by = Math.floor(id / this.cw) % this.ch * 4, bz = Math.floor(id / (this.cw * this.ch)) * 4;
      for (let i = 0; i < 64; i++) {
        const x = bx + (i & 3), y = by + (i >> 2 & 3), z = bz + (i >> 4);
        if (x < this.world.width && y < this.world.height && z < this.world.depth) this.renderCells[(z * this.world.height + y) * this.world.width + x] = values?.[i] ?? 0;
      }
    }
    id(value) {
      if (!Number.isInteger(value) || value < 0 || value >= this.cw * this.ch * this.cd) throw new Error("Invalid voxel chunk index");
    }
    block(value) {
      if (!Number.isInteger(value) || value < 0 || value > this.world.materials.length) throw new Error("Invalid voxel block ID");
    }
    cell(id, cell, value) {
      this.block(value);
      if (value && (id % this.cw * 4 + (cell & 3) >= this.world.width || Math.floor(id / this.cw) % this.ch * 4 + (cell >> 2 & 3) >= this.world.height || Math.floor(id / (this.cw * this.ch)) * 4 + (cell >> 4) >= this.world.depth)) throw new Error("Solid chunk cell outside world");
    }
    replace(id, values) {
      this.id(id);
      if (!Array.isArray(values) || values.length !== 64) throw new Error("Voxel chunks need exactly 64 block IDs");
      for (let cell = 0; cell < 64; cell++) this.cell(id, cell, values[cell]);
      const count = values.reduce((n, v) => n + (v !== 0 ? 1 : 0), 0);
      if (!count) {
        this.remove(id);
        return;
      }
      if (!this.raw.has(id) && this.raw.size >= MAX_RESIDENT_CHUNKS) throw new Error("Chunked world exceeds resident chunk budget");
      const raw = values.slice();
      this.raw.set(id, raw);
      this.populations.set(id, count);
      this.occupied[id] = 1;
      this.mirror(id, raw);
      this.proxies.set(id, new Proxy(raw, {
        get: (t, key2, receiver) => key2 === "toJSON" ? () => this.raw.get(id) ?? Array(64).fill(0) : typeof key2 === "string" && /^\d+$/.test(key2) ? this.raw.get(id)?.[Number(key2)] ?? 0 : Reflect.get(t, key2, receiver),
        set: (_t, key2, value) => {
          if (typeof key2 !== "string" || !/^\d+$/.test(key2) || Number(key2) >= 64) throw new Error("Voxel chunks have fixed length");
          this.writeChunk(id, Number(key2), value);
          return true;
        },
        deleteProperty: (_t, key2) => {
          const cell = Number(key2);
          if (!Number.isInteger(cell) || cell < 0 || cell >= 64) throw new Error("Invalid chunk cell");
          this.writeChunk(id, cell, 0);
          return true;
        },
        defineProperty: () => {
          throw new Error("Chunk cells cannot be redefined");
        }
      }));
      this.revision++;
    }
    remove(id) {
      this.id(id);
      if (this.raw.delete(id)) {
        this.mirror(id);
        this.proxies.delete(id);
        this.populations.delete(id);
        if (this.occupied instanceof Uint8Array) this.occupied[id] = 0;
        else delete this.occupied[id];
        this.revision++;
      }
    }
    writeChunk(id, cell, value) {
      this.cell(id, cell, value);
      let raw = this.raw.get(id);
      if (!raw) {
        if (!value) return;
        this.replace(id, Array(64).fill(0).map((_, i) => i === cell ? value : 0));
        return;
      }
      const previous = raw[cell];
      if (previous === value) return;
      raw[cell] = value;
      if (this.renderCells) {
        const x = id % this.cw * 4 + (cell & 3), y = Math.floor(id / this.cw) % this.ch * 4 + (cell >> 2 & 3), z = Math.floor(id / (this.cw * this.ch)) * 4 + (cell >> 4);
        this.renderCells[(z * this.world.height + y) * this.world.width + x] = value;
      }
      const count = this.populations.get(id) + (value ? 1 : 0) - (previous ? 1 : 0);
      if (!count) this.remove(id);
      else {
        this.populations.set(id, count);
        this.revision++;
      }
    }
    /** Fill only intersecting chunks; preflight capacity before changing terrain. */
    fill(from, size, block) {
      const end = from.map((v, i) => v + size[i]), lo = from.map((v) => v >> 2), hi = end.map((v) => v - 1 >> 2);
      let ids;
      if (block === 0) ids = [...this.raw.keys()];
      else {
        if ((hi[0] - lo[0] + 1) * (hi[1] - lo[1] + 1) * (hi[2] - lo[2] + 1) > MAX_RESIDENT_CHUNKS) throw new Error("Chunked world exceeds resident chunk budget");
        ids = [];
        let count = this.raw.size;
        for (let z = lo[2]; z <= hi[2]; z++) for (let y = lo[1]; y <= hi[1]; y++) for (let x = lo[0]; x <= hi[0]; x++) {
          const id = (z * this.ch + y) * this.cw + x;
          ids.push(id);
          if (!this.raw.has(id) && ++count > MAX_RESIDENT_CHUNKS) throw new Error("Chunked world exceeds resident chunk budget");
        }
      }
      for (const id of ids) {
        const bx = id % this.cw * 4, by = Math.floor(id / this.cw) % this.ch * 4, bz = Math.floor(id / (this.cw * this.ch)) * 4;
        for (let z = Math.max(from[2], bz); z < Math.min(end[2], bz + 4); z++)
          for (let y = Math.max(from[1], by); y < Math.min(end[1], by + 4); y++)
            for (let x = Math.max(from[0], bx); x < Math.min(end[0], bx + 4); x++) this.writeChunk(id, ((z & 3) * 4 + (y & 3)) * 4 + (x & 3), block);
      }
    }
    readFlat(i) {
      const { width, height, depth } = this.world;
      if (!Number.isInteger(i) || i < 0 || i >= width * height * depth) return void 0;
      const x = i % width, yz = Math.floor(i / width), y = yz % height, z = Math.floor(yz / height);
      return this.raw.get(((z >> 2) * this.ch + (y >> 2)) * this.cw + (x >> 2))?.[((z & 3) * 4 + (y & 3)) * 4 + (x & 3)] ?? 0;
    }
    writeFlat(i, value) {
      const { width, height, depth } = this.world;
      if (!Number.isInteger(i) || i < 0 || i >= width * height * depth) throw new Error("Voxel cell index outside world");
      const x = i % width, yz = Math.floor(i / width), y = yz % height, z = Math.floor(yz / height);
      this.writeChunk(((z >> 2) * this.ch + (y >> 2)) * this.cw + (x >> 2), ((z & 3) * 4 + (y & 3)) * 4 + (x & 3), value);
    }
    validate() {
      if (this.world.width !== this.dimensions[0] || this.world.height !== this.dimensions[1] || this.world.depth !== this.dimensions[2]) throw new Error("Recreate chunked worlds to resize them");
      if (this.materialCount !== this.world.materials.length) {
        for (const raw of this.raw.values()) for (const block of raw) this.block(block);
        this.materialCount = this.world.materials.length;
      }
      if (this.world.cells !== this.cells || this.world.chunks !== this.publicChunks) throw new Error("Use cell writes or recreate a chunked world to replace its storage");
    }
  };
  var stores = /* @__PURE__ */ new WeakMap();
  function chunkStore(world) {
    return stores.get(world) ?? stores.get(rawValue(world));
  }
  function ownChunks(world) {
    world = rawValue(world);
    let store = stores.get(world);
    if (store) return store;
    store = new ChunkStore(world, world.chunks);
    stores.set(world, store);
    ownValue(world);
    ownValue(store.publicChunks);
    ownValue(store.cells);
    world.chunks = store.publicChunks;
    Object.defineProperty(world, "cells", { value: store.cells, writable: true, configurable: true, enumerable: false });
    return store;
  }

  // src/pixel3d/voxel.ts
  var worldSnapshots = /* @__PURE__ */ new WeakMap();
  function inspectWorld(world) {
    let snapshot = worldSnapshots.get(world);
    const width = Math.ceil(world.width / 4), height = Math.ceil(world.height / 4);
    const length = width * height * Math.ceil(world.depth / 4);
    if (!snapshot || snapshot.width !== world.width || snapshot.height !== world.height || snapshot.depth !== world.depth) {
      snapshot = {
        width: world.width,
        height: world.height,
        depth: world.depth,
        materialCount: -1,
        cells: new Uint16Array(world.cells.length),
        populations: new Uint8Array(length),
        chunks: { width, height, depth: Math.ceil(world.depth / 4), occupied: new Uint8Array(length), count: 0 }
      };
      worldSnapshots.set(world, snapshot);
    }
    const { cells, populations, chunks } = snapshot, limit = world.materials.length;
    const validateAll = snapshot.materialCount !== limit;
    for (let i = 0; i < world.cells.length; i++) {
      const block = world.cells[i], previous = cells[i];
      if (block === previous && !validateAll) continue;
      if (!Number.isInteger(block) || block < 0 || block > limit) {
        worldSnapshots.delete(world);
        throw new Error("Voxel world needs material names and an exactly sized array of valid block IDs");
      }
      if (!!block !== !!previous) {
        const x = i % world.width, yz = Math.floor(i / world.width);
        const y = yz % world.height, z = Math.floor(yz / world.height);
        const chunk = ((z >> 2) * height + (y >> 2)) * width + (x >> 2);
        populations[chunk] += block ? 1 : -1;
        if (populations[chunk] === 1 && block) {
          chunks.occupied[chunk] = 1;
          chunks.count++;
        }
        if (populations[chunk] === 0 && !block) {
          chunks.occupied[chunk] = 0;
          chunks.count--;
        }
      }
      cells[i] = block;
    }
    snapshot.materialCount = limit;
    return chunks;
  }
  function prepareVoxelChunks(world) {
    if (world.storage === "chunked" && !chunkStore(world)) validateWorld(world);
    const store = chunkStore(world);
    if (store) return sparseMetadata(store);
    return inspectWorld(world);
  }
  var sparseChunks = /* @__PURE__ */ new WeakMap();
  function sparseMetadata(store) {
    let chunks = sparseChunks.get(store);
    if (!chunks) {
      chunks = { width: store.cw, height: store.ch, depth: store.cd, occupied: store.occupied, count: 0 };
      sparseChunks.set(store, chunks);
    }
    chunks.count = store.raw.size;
    return chunks;
  }
  function validatedVoxelChunks(world) {
    const store = chunkStore(world);
    return store ? sparseMetadata(store) : worldSnapshots.get(world)?.chunks;
  }
  function integer(value, min, max, label) {
    if (typeof value !== "number" || !Number.isInteger(value) || value < min || value > max) {
      throw new Error(`${label} must be an integer from ${min} to ${max}`);
    }
    return value;
  }
  function validateWorld(value) {
    if (!value || typeof value !== "object") throw new Error("Voxel world must be an object");
    const world = rawValue(value);
    if (chunkStore(world) && world.storage !== "chunked") throw new Error("Chunked world storage cannot be changed");
    integer(world.width, 1, MAX_WORLD_AXIS, "Voxel width");
    integer(world.height, 1, MAX_WORLD_AXIS, "Voxel height");
    integer(world.depth, 1, world.storage === "chunked" ? MAX_WORLD_DEPTH : 24, "Voxel depth");
    if (world.renderDistance !== void 0 && (!Number.isFinite(world.renderDistance) || world.renderDistance <= 0 || world.renderDistance > 4096)) throw new Error("Voxel renderDistance must be in (0, 4096]");
    if (world.storage !== "chunked" && world.width * world.height * world.depth > 48 * 48 * 24) {
      throw new Error("Voxel world must contain at most 55296 cells");
    }
    if (!Array.isArray(world.materials) || world.materials.length < 1 || world.materials.length > 256 || !world.materials.every((name2) => typeof name2 === "string" && name2.length > 0)) {
      throw new Error("Voxel world needs material names and an exactly sized array of valid block IDs");
    }
    if (world.storage === "chunked") {
      if (world.width * world.height * world.depth > 2147483647) throw new Error("Chunked world exceeds logical cell limit");
      if (world.chunks !== void 0 && (!world.chunks || typeof world.chunks !== "object" || Array.isArray(world.chunks))) throw new Error("Chunked world chunks must be a record");
      (chunkStore(world) ?? ownChunks(world)).validate();
      return world;
    }
    if (world.storage !== void 0) throw new Error("Unknown voxel storage");
    if (!Array.isArray(world.cells) || world.cells.length !== world.width * world.height * world.depth) throw new Error("Voxel world needs material names and an exactly sized array of valid block IDs");
    inspectWorld(world);
    return world;
  }
  function voxelWorld(width, height, depth, materials, options = {}) {
    if (!options || typeof options !== "object" || Array.isArray(options)) throw new Error("Voxel world options must be an object");
    const opts = options;
    if (Object.keys(opts).some((k) => !["seed", "biome", "spawn", "renderDistance"].includes(k))) throw new Error("Unknown voxel world option");
    const world = {
      width,
      height,
      depth,
      materials: Array.isArray(materials) ? materials.slice() : materials,
      seed: opts.seed ?? 0,
      biome: opts.biome ?? "meadow",
      spawn: opts.spawn ?? { x: 0.5, y: 0.5, z: 1, angle: 0, pitch: 0, vz: 0 },
      storage: "chunked",
      chunks: {},
      renderDistance: opts.renderDistance ?? 128
    };
    return validateWorld(world);
  }
  function index(world, x, y, z) {
    return (z * world.height + y) * world.width + x;
  }
  function voxelGet(world, x, y, z) {
    if (x < 0 || y < 0 || z < 0 || x >= world.width || y >= world.height || z >= world.depth) return 0;
    const store = chunkStore(world);
    return store ? store.readFlat(index(world, x, y, z)) : world.cells[index(world, x, y, z)];
  }
  function voxelRead(worldValue, xValue, yValue, zValue) {
    const world = validateWorld(worldValue);
    const x = integer(xValue, 0, world.width - 1, "Voxel x");
    const y = integer(yValue, 0, world.height - 1, "Voxel y");
    const z = integer(zValue, 0, world.depth - 1, "Voxel z");
    return voxelGet(world, x, y, z);
  }
  function voxelFill(worldValue, fromValue, sizeValue, blockValue) {
    const world = validateWorld(worldValue);
    if (!Array.isArray(fromValue) || !Array.isArray(sizeValue) || fromValue.length !== 3 || sizeValue.length !== 3) {
      throw new Error("Voxel fill needs from and size arrays with three integers");
    }
    const limits = [world.width, world.height, world.depth];
    const from = fromValue.map((v, i) => integer(v, 0, limits[i] - 1, "Voxel fill origin"));
    const size = sizeValue.map((v, i) => integer(v, 1, limits[i] - from[i], "Voxel fill size"));
    const block = integer(blockValue, 0, world.materials.length, "Voxel fill block");
    const store = chunkStore(world);
    if (store) {
      store.fill(from, size, block);
      return world;
    }
    for (let z = from[2]; z < from[2] + size[2]; z++) for (let y = from[1]; y < from[1] + size[1]; y++) {
      for (let x = from[0]; x < from[0] + size[0]; x++) world.cells[index(world, x, y, z)] = block;
    }
    return world;
  }
  function noise2(x, y, seed) {
    let hash = Math.imul(x, 73856093) ^ Math.imul(y, 19349663) ^ seed;
    hash = Math.imul(hash ^ hash >>> 13, 1274126177);
    return (hash >>> 0) / 4294967296;
  }
  function voxelGenerate(seedValue, biomeValue = "meadow") {
    const seed = integer(seedValue, 0, 4294967295, "Voxel seed");
    if (biomeValue !== "meadow" && biomeValue !== "ember") throw new Error("Voxel biome must be meadow or ember");
    const world = {
      width: 20,
      height: 20,
      depth: 10,
      seed,
      biome: biomeValue,
      materials: [
        "miners/bedrock",
        "miners/stone",
        biomeValue === "ember" ? "miners/ash" : "miners/grass",
        "miners/wood",
        "miners/copper",
        biomeValue === "ember" ? "miners/ember" : "miners/leaves"
      ],
      cells: Array(4e3).fill(0),
      spawn: { x: 4.5, y: 4.5, z: 3, angle: 0, pitch: 0, vz: 0 }
    };
    const set = (x, y, z, block) => {
      world.cells[index(world, x, y, z)] = block;
    };
    for (let y = 0; y < 20; y++) for (let x = 0; x < 20; x++) {
      const camp = x < 9 && y < 9;
      const top = camp ? 3 : 3 + Math.floor(noise2(Math.floor(x / 3), Math.floor(y / 3), seed + (biomeValue === "ember" ? 137 : 0)) * 3);
      for (let z = 0; z < top; z++) set(x, y, z, z === 0 ? 1 : z === top - 1 ? 3 : noise2(x + z * 13, y, seed) > 0.87 ? 5 : 2);
      if (!camp && x > 1 && y > 1 && x < 18 && y < 18 && noise2(x, y, seed + 1) > 0.94) {
        for (let z = top; z < top + 2; z++) set(x, y, z, 4);
        set(x, y, top + 2, 6);
      }
    }
    for (let x = 8; x < 19; x++) for (let y = 9; y <= 14; y++) {
      const floor = x < 10 ? 3 : x < 12 ? 2 : 1;
      for (let z = floor; z <= (x < 12 ? 8 : 3); z++) set(x, y, z, 0);
      if (x >= 12) set(x, y, 4, 2);
    }
    for (let x = 12; x < 19; x++) {
      set(x, 8, 2, noise2(x, 8, seed) > 0.4 ? 5 : 2);
      set(x, 15, 2, noise2(x, 15, seed) > 0.4 ? 5 : 2);
    }
    for (let y = 9; y <= 14; y++) for (let z = 1; z <= 4; z++) set(19, y, z, 2);
    for (let x = 3; x <= 5; x++) for (let y = 3; y <= 5; y++) set(x, y, 2, 1);
    for (const [x, y, z, block] of [
      [7, 4, 3, 4],
      [7, 4, 4, 4],
      [7, 5, 3, 4],
      [8, 6, 3, 2],
      [8, 6, 4, 2],
      [8, 7, 3, 2],
      [9, 6, 3, 5],
      [9, 7, 3, 5]
    ]) set(x, y, z, block);
    return world;
  }
  function chunkEntry(chunks, x, y, z, tx, ty, tz, dx, dy, dz, sx, sy, sz, maxDistance) {
    let ex = Number.isFinite(tx) ? tx + (sx > 0 ? 3 - (x & 3) : x & 3) * dx : Infinity;
    let ey = Number.isFinite(ty) ? ty + (sy > 0 ? 3 - (y & 3) : y & 3) * dy : Infinity;
    let ez = Number.isFinite(tz) ? tz + (sz > 0 ? 3 - (z & 3) : z & 3) * dz : Infinity;
    x >>= 2;
    y >>= 2;
    z >>= 2;
    const width = chunks.width, height = chunks.height, depth = chunks.depth;
    const stepX = dx * 4, stepY = dy * 4, stepZ = dz * 4;
    const exitX = sx > 0 ? width : -1, exitY = sy > 0 ? height : -1, exitZ = sz > 0 ? depth : -1;
    let cellIndex = (z * height + y) * width + x;
    let entry = 0;
    while (true) {
      if (chunks.occupied[cellIndex]) return entry;
      const axis = ex < ey && ex < ez ? 0 : ey < ez ? 1 : 2;
      const next2 = axis === 0 ? ex : axis === 1 ? ey : ez;
      if (!Number.isFinite(next2) || next2 > maxDistance) return Infinity;
      const tolerance = 1e-9 * Math.max(1, next2);
      if (axis === 0 ? ey - next2 <= tolerance || ez - next2 <= tolerance : axis === 1 ? ex - next2 <= tolerance || ez - next2 <= tolerance : ex - next2 <= tolerance || ey - next2 <= tolerance) return entry;
      entry = next2;
      if (axis === 0) {
        x += sx;
        ex += stepX;
        cellIndex += sx;
        if (x === exitX) return Infinity;
      } else if (axis === 1) {
        y += sy;
        ey += stepY;
        cellIndex += sy * width;
        if (y === exitY) return Infinity;
      } else {
        z += sz;
        ez += stepZ;
        cellIndex += sz * width * height;
        if (z === exitZ) return Infinity;
      }
    }
  }
  function voxelRay(world, origin, ray, maxDistance, output, chunks) {
    const store = chunkStore(world);
    return traceVoxelRay(
      world,
      store?.renderCells ?? world.cells,
      store?.renderCells ? void 0 : store,
      origin.x,
      origin.y,
      origin.z,
      ray[0],
      ray[1],
      ray[2],
      Math.abs(1 / ray[0]),
      Math.abs(1 / ray[1]),
      Math.abs(1 / ray[2]),
      maxDistance,
      output,
      chunks
    );
  }
  function traceVoxelRay(world, cells, store, ox, oy, oz, rx, ry, rz, dx, dy, dz, maxDistance, output, chunks, crossings, column = 0, row = 0, entryFace = 2) {
    let x = Math.floor(ox), y = Math.floor(oy), z = Math.floor(oz);
    const width = world.width, height = world.height, depth = world.depth;
    let lastChunk = -1, blocks;
    if (x < 0 || y < 0 || z < 0 || x >= width || y >= height || z >= depth) return null;
    const sx = rx < 0 ? -1 : 1, sy = ry < 0 ? -1 : 1, sz = rz < 0 ? -1 : 1;
    const stepY = sy * width, stepZ = sz * width * height;
    let cellIndex = (z * height + y) * width + x;
    let tx = rx === 0 ? Infinity : (sx < 0 ? ox - x : x + 1 - ox) * dx;
    let ty = ry === 0 ? Infinity : (sy < 0 ? oy - y : y + 1 - oy) * dy;
    let tz = rz === 0 ? Infinity : (sz < 0 ? oz - z : z + 1 - oz) * dz;
    if (chunks && (rx !== 0 || ry !== 0 || rz !== 0)) {
      const entry = chunkEntry(chunks, x, y, z, tx, ty, tz, dx, dy, dz, sx, sy, sz, maxDistance);
      if (!Number.isFinite(entry)) return null;
      const beforeEntry = entry - 1e-9 * Math.max(1, entry);
      if (crossings) {
        if (tx < beforeEntry) {
          const offset = column * crossings.strideX;
          const count = crossingBefore(crossings.x, offset, crossings.strideX, beforeEntry, dx);
          x += sx * count;
          tx = crossings.x[offset + count];
        }
        if (ty < beforeEntry) {
          const offset = column * crossings.strideY;
          const count = crossingBefore(crossings.y, offset, crossings.strideY, beforeEntry, dy);
          y += sy * count;
          ty = crossings.y[offset + count];
        }
        if (tz < beforeEntry) {
          const offset = row * crossings.strideZ;
          const count = crossingBefore(crossings.z, offset, crossings.strideZ, beforeEntry, dz);
          z += sz * count;
          tz = crossings.z[offset + count];
        }
      } else {
        while (tx < beforeEntry) {
          x += sx;
          tx += dx;
        }
        while (ty < beforeEntry) {
          y += sy;
          ty += dy;
        }
        while (tz < beforeEntry) {
          z += sz;
          tz += dz;
        }
      }
      cellIndex = (z * height + y) * width + x;
    }
    if (x < 0 || y < 0 || z < 0 || x >= width || y >= height || z >= depth) return null;
    const exitX = sx > 0 ? width : -1, exitY = sy > 0 ? height : -1, exitZ = sz > 0 ? depth : -1;
    let distance = 0, face = entryFace;
    while (distance <= maxDistance) {
      let block;
      if (store) {
        const chunk = ((z >> 2) * store.ch + (y >> 2)) * store.cw + (x >> 2);
        if (chunk !== lastChunk) {
          blocks = store.raw.get(chunk);
          lastChunk = chunk;
        }
        block = blocks?.[((z & 3) * 4 + (y & 3)) * 4 + (x & 3)] ?? 0;
      } else block = cells[cellIndex];
      if (block) {
        if (!output) return { x, y, z, block, distance, face };
        output.x = x;
        output.y = y;
        output.z = z;
        output.block = block;
        output.distance = distance;
        output.face = face;
        return output;
      }
      if (tx < ty && tx < tz) {
        face = 0;
        distance = tx;
        tx += dx;
        x += sx;
        cellIndex += sx;
        if (x === exitX) break;
      } else if (ty < tz) {
        face = 1;
        distance = ty;
        ty += dy;
        y += sy;
        cellIndex += stepY;
        if (y === exitY) break;
      } else {
        face = 2;
        distance = tz;
        tz += dz;
        z += sz;
        cellIndex += stepZ;
        if (z === exitZ) break;
      }
    }
    return null;
  }
  var sideShade = Uint8Array.from({ length: 256 }, (_, channel) => Math.floor(channel * 0.8));
  var frontShade = Uint8Array.from({ length: 256 }, (_, channel) => Math.floor(channel * 0.65));
  function wrappedTexel(point, size) {
    const wrapped = point - Math.trunc(point) + 1;
    return Math.floor((wrapped >= 1 ? wrapped - 1 : wrapped) * size);
  }
  function traceTerrainPose(world, cells, store, origin, rx, ry, rz, limit, output, chunks) {
    const { x, y, z } = origin;
    const enterX = terrainEntry(x, rx, world.width);
    const enterY = terrainEntry(y, ry, world.height);
    const enterZ = terrainEntry(z, rz, world.depth);
    const entry = Math.max(enterX, enterY, enterZ);
    if (entry > limit) return null;
    if (entry < 0) {
      return traceVoxelRay(
        world,
        cells,
        store,
        x,
        y,
        z,
        rx,
        ry,
        rz,
        Math.abs(1 / rx),
        Math.abs(1 / ry),
        Math.abs(1 / rz),
        limit,
        output,
        chunks
      );
    }
    const exit = Math.min(
      rx === 0 ? Infinity : ((rx > 0 ? world.width : 0) - x) / rx,
      ry === 0 ? Infinity : ((ry > 0 ? world.height : 0) - y) / ry,
      rz === 0 ? Infinity : ((rz > 0 ? world.depth : 0) - z) / rz
    );
    if (entry >= exit) return null;
    const start = entry + Math.min(1e-7, (exit - entry) / 2);
    const face = entry === enterX ? 0 : entry === enterY ? 1 : 2;
    const hit = traceVoxelRay(
      world,
      cells,
      store,
      x + rx * start,
      y + ry * start,
      z + rz * start,
      rx,
      ry,
      rz,
      Math.abs(1 / rx),
      Math.abs(1 / ry),
      Math.abs(1 / rz),
      limit - start,
      output,
      chunks,
      void 0,
      0,
      0,
      face
    );
    if (hit) hit.distance += hit.distance === 0 ? entry : start;
    return hit;
  }
  function terrainEntry(origin, direction, end) {
    if (origin === 0 && direction < 0) return Infinity;
    if (origin <= 0 && direction > 0) return -origin / direction;
    if (origin >= end && direction < 0) return (end - origin) / direction;
    return origin < 0 || origin >= end ? Infinity : -Infinity;
  }
  function voxelTarget(worldValue, playerValue) {
    const world = validateWorld(worldValue), player = validatePlayer(playerValue, world);
    const a = player.angle * Math.PI / 180, p = player.pitch * Math.PI / 180;
    return voxelRay(
      world,
      { x: player.x, y: player.y, z: player.z + 1.25 },
      [Math.cos(a) * Math.cos(p), Math.sin(a) * Math.cos(p), Math.sin(p)],
      3
    );
  }
  function validatePlayer(value, world) {
    if (!value || typeof value !== "object") throw new Error("Voxel player must be an object");
    const player = value;
    if (![player.x, player.y, player.z, player.angle, player.pitch, player.vz].every(Number.isFinite)) {
      throw new Error("Voxel player needs finite x, y, z, angle, pitch and vz");
    }
    if (player.x < 0.25 || player.y < 0.25 || player.x > world.width - 0.25 || player.y > world.height - 0.25 || player.z < 1 || player.z + 1.6 > world.depth || Math.abs(player.vz) > 1 || Math.abs(player.pitch) > 90) {
      throw new Error("Voxel player must be inside movement bounds, with pitch within 90 degrees and vz within 1");
    }
    return player;
  }
  function voxelMine(worldValue, playerValue) {
    const world = validateWorld(worldValue);
    const hit = voxelTarget(world, playerValue);
    if (!hit || hit.block === 1) return { block: 0, hit };
    world.cells[index(world, hit.x, hit.y, hit.z)] = 0;
    return { block: hit.block, hit };
  }
  function clearBody(world, x, y, z) {
    if (x < 0.25 || y < 0.25 || x > world.width - 0.25 || y > world.height - 0.25 || z < 1 || z + 1.6 > world.depth) return false;
    for (const dx of [-0.24, 0.24]) for (const dy of [-0.24, 0.24]) {
      for (let bz = Math.floor(z + 1e-3); bz <= Math.floor(z + 1.599); bz++) {
        if (voxelGet(world, Math.floor(x + dx), Math.floor(y + dy), bz)) return false;
      }
    }
    return true;
  }
  function voxelMove(worldValue, playerValue, dxValue, dyValue, jumpValue = false, movementValue = {}) {
    const world = validateWorld(worldValue), p = { ...validatePlayer(playerValue, world) };
    if (!movementValue || typeof movementValue !== "object" || Array.isArray(movementValue) || Object.keys(movementValue).some((key2) => !["jumpSpeed", "gravity", "autoStep"].includes(key2))) {
      throw new Error("Voxel movement options accept jumpSpeed, gravity and autoStep");
    }
    const { jumpSpeed = 0.28, gravity = 0.035, autoStep = true } = movementValue;
    if (!Number.isFinite(jumpSpeed) || jumpSpeed <= 0 || jumpSpeed > 1 || !Number.isFinite(gravity) || gravity <= 0 || gravity > 0.3 || typeof autoStep !== "boolean") {
      throw new Error("Voxel movement needs jumpSpeed in (0, 1], gravity in (0, 0.3] and boolean autoStep");
    }
    if (typeof dxValue !== "number" || typeof dyValue !== "number" || !Number.isFinite(dxValue) || !Number.isFinite(dyValue) || Math.hypot(dxValue, dyValue) > 1 || typeof jumpValue !== "boolean") {
      throw new Error("Voxel movement needs finite deltas of at most one tile and a boolean jump");
    }
    const grounded = !clearBody(world, p.x, p.y, p.z - 0.05);
    if (jumpValue && grounded) p.vz = jumpSpeed;
    p.vz = Math.max(-0.3, p.vz - gravity);
    const steps = Math.max(1, Math.ceil(Math.max(Math.abs(dxValue), Math.abs(dyValue), Math.abs(p.vz)) / 0.05));
    for (let i = 0; i < steps; i++) {
      for (const [axis, delta] of [["x", dxValue / steps], ["y", dyValue / steps]]) {
        const x = p.x + (axis === "x" ? delta : 0), y = p.y + (axis === "y" ? delta : 0);
        if (clearBody(world, x, y, p.z)) p[axis] += delta;
        else if (autoStep && grounded && delta !== 0 && clearBody(world, x, y, Math.floor(p.z) + 1)) {
          p.z = Math.floor(p.z) + 1;
          p[axis] += delta;
          p.vz = 0;
        }
      }
      if (clearBody(world, p.x, p.y, p.z + p.vz / steps)) p.z += p.vz / steps;
      else {
        if (p.vz < 0) p.z = Math.round(p.z);
        p.vz = 0;
      }
    }
    return p;
  }
  var crossingScratch = /* @__PURE__ */ new WeakMap();
  function fillCrossings(values, offset, stride, position, component, delta) {
    const cell = Math.floor(position);
    let next2 = component === 0 ? Infinity : (component < 0 ? position - cell : cell + 1 - position) * delta;
    for (let i = 0; i < stride; i++) {
      values[offset + i] = next2;
      next2 += delta;
    }
  }
  function crossingBefore(values, offset, stride, before, delta) {
    let count = Math.max(0, Math.min(stride - 1, Math.ceil((before - values[offset]) / delta)));
    while (count < stride - 1 && values[offset + count] < before) count++;
    while (count > 0 && values[offset + count - 1] >= before) count--;
    return count;
  }
  function rayCrossings(world, origin, rays, owner) {
    const previous = crossingScratch.get(owner);
    const strideX = world.width + 1, strideY = world.height + 1, strideZ = world.depth + 1;
    const sameRays = previous && previous.angle === rays.angle && previous.fov === rays.fov && previous.width === rays.width && previous.height === rays.height;
    const x = previous?.x.length === rays.width * strideX ? previous.x : new Float64Array(rays.width * strideX);
    const y = previous?.y.length === rays.width * strideY ? previous.y : new Float64Array(rays.width * strideY);
    const z = previous?.z.length === rays.height * strideZ ? previous.z : new Float64Array(rays.height * strideZ);
    if (!sameRays || previous.originX !== origin.x || previous.strideX !== strideX) {
      for (let column = 0; column < rays.width; column++)
        fillCrossings(x, column * strideX, strideX, origin.x, rays.columns[column * 4], rays.columns[column * 4 + 2]);
    }
    if (!sameRays || previous.originY !== origin.y || previous.strideY !== strideY) {
      for (let column = 0; column < rays.width; column++)
        fillCrossings(y, column * strideY, strideY, origin.y, rays.columns[column * 4 + 1], rays.columns[column * 4 + 3]);
    }
    if (!sameRays || previous.originZ !== origin.z || previous.strideZ !== strideZ) {
      for (let row = 0; row < rays.height; row++)
        fillCrossings(z, row * strideZ, strideZ, origin.z, rays.rows[row * 2], rays.rows[row * 2 + 1]);
    }
    const result = {
      originX: origin.x,
      originY: origin.y,
      originZ: origin.z,
      angle: rays.angle,
      fov: rays.fov,
      width: rays.width,
      height: rays.height,
      strideX,
      strideY,
      strideZ,
      x,
      y,
      z
    };
    crossingScratch.set(owner, result);
    return result;
  }
  var cameraRayScratch = /* @__PURE__ */ new WeakMap();
  function cameraRays(camera, fov, width, height, depth) {
    if ((camera.pitch ?? 0) !== 0) return null;
    const angle = camera.angle;
    let cached = cameraRayScratch.get(depth);
    if (cached && cached.width === width && cached.height === height && cached.angle === angle && cached.fov === fov) return cached;
    const a = angle * Math.PI / 180, ca = Math.cos(a), sa = Math.sin(a);
    const scale = Math.tan(fov * Math.PI / 360);
    const columns = cached?.columns.length === width * 4 ? cached.columns : new Float64Array(width * 4);
    const rows2 = cached?.rows.length === height * 2 ? cached.rows : new Float64Array(height * 2);
    const longitudes = cached?.longitudes.length === width ? cached.longitudes : new Float64Array(width);
    for (let x = 0; x < width; x++) {
      const u = (2 * x / width - 1) * scale, i = x * 4;
      const rx = ca - sa * u, ry = sa + ca * u;
      columns[i] = rx;
      columns[i + 1] = ry;
      columns[i + 2] = Math.abs(1 / rx);
      columns[i + 3] = Math.abs(1 / ry);
      longitudes[x] = Math.atan2(ry, rx);
    }
    for (let y = 0; y < height; y++) {
      const rz = (height / 2 - y - 0.5) / height;
      rows2[y * 2] = rz;
      rows2[y * 2 + 1] = Math.abs(1 / rz);
    }
    cached = { width, height, angle, fov, columns, rows: rows2, longitudes };
    cameraRayScratch.set(depth, cached);
    return cached;
  }
  var chunkBoundsCache = /* @__PURE__ */ new WeakMap();
  function solidChunkBounds(store) {
    const cached = chunkBoundsCache.get(store);
    if (cached?.revision === store.revision) return cached.bounds;
    const bounds = [];
    for (const [id, blocks] of store.raw) {
      let x0 = 4, y0 = 4, z0 = 4, x1 = 0, y1 = 0, z1 = 0;
      for (let i = 0; i < 64; i++) {
        if (!blocks[i]) continue;
        const x2 = i & 3, y2 = i >> 2 & 3, z2 = i >> 4;
        x0 = Math.min(x0, x2);
        y0 = Math.min(y0, y2);
        z0 = Math.min(z0, z2);
        x1 = Math.max(x1, x2 + 1);
        y1 = Math.max(y1, y2 + 1);
        z1 = Math.max(z1, z2 + 1);
      }
      const x = id % store.cw * 4;
      const y = Math.floor(id / store.cw) % store.ch * 4;
      const z = Math.floor(id / (store.cw * store.ch)) * 4;
      bounds.push(x + x0, y + y0, z + z0, x + x1, y + y1, z + z1);
    }
    chunkBoundsCache.set(store, { revision: store.revision, bounds });
    return bounds;
  }
  var visibilityScratch = /* @__PURE__ */ new WeakMap();
  function visibleVoxelTiles(store, origin, ca, sa, cp, sp, c, s, fovScale, width, height, depth) {
    const tileWidth = Math.ceil(width / 8), tileHeight = Math.ceil(height / 8);
    let tiles = visibilityScratch.get(depth);
    if (tiles?.length !== tileWidth * tileHeight) {
      tiles = new Uint8Array(tileWidth * tileHeight);
      visibilityScratch.set(depth, tiles);
    } else tiles.fill(0);
    const bounds = solidChunkBounds(store);
    for (let i = 0; i < bounds.length; i += 6) {
      let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
      let near = Infinity, far = -Infinity;
      let outside = 15;
      for (let corner = 0; corner < 8; corner++) {
        const x = bounds[i + (corner & 1 ? 3 : 0)] - origin.x;
        const localY = bounds[i + (corner & 2 ? 4 : 1)] - origin.y;
        const localZ = bounds[i + (corner & 4 ? 5 : 2)] - origin.z;
        const y = c * localY - s * localZ, z = s * localY + c * localZ;
        const heading = x * ca + y * sa;
        const forward = cp * heading + sp * z;
        near = Math.min(near, forward);
        far = Math.max(far, forward);
        const side = -sa * x + ca * y, up = cp * z - sp * heading;
        outside &= (side < -fovScale * forward - 1e-7 ? 1 : 0) | (side > fovScale * forward + 1e-7 ? 2 : 0) | (up < -0.5 * forward - 1e-7 ? 4 : 0) | (up > 0.5 * forward + 1e-7 ? 8 : 0);
        if (forward <= 1e-7) continue;
        const px = (1 + side / (forward * fovScale)) * width / 2;
        const py = height / 2 - 0.5 - up / forward * height;
        minX = Math.min(minX, px);
        maxX = Math.max(maxX, px);
        minY = Math.min(minY, py);
        maxY = Math.max(maxY, py);
      }
      if (outside || far < -1e-7) continue;
      if (near <= 1e-7) return void 0;
      const left = Math.max(0, Math.floor((minX - 1) / 8));
      const right = Math.min(tileWidth - 1, Math.floor((maxX + 1) / 8));
      const top = Math.max(0, Math.floor((minY - 1) / 8));
      const bottom = Math.min(tileHeight - 1, Math.floor((maxY + 1) / 8));
      if (left > right) continue;
      for (let row = top; row <= bottom; row++) {
        tiles.fill(1, row * tileWidth + left, row * tileWidth + right + 1);
      }
    }
    return tiles;
  }
  function renderVoxels(world, camera, textures, sky, fov, width, height, buffer, depth, time, preparedChunks, preserveBackdrop = false) {
    const pose = camera.terrainPose;
    const eye = (camera.z ?? 0) + 1.25, a = camera.angle * Math.PI / 180, p = (camera.pitch ?? 0) * Math.PI / 180;
    const ca = Math.cos(a), sa = Math.sin(a), cp = Math.cos(p), sp = Math.sin(p);
    const scale = Math.tan(fov * Math.PI / 360);
    if (![camera.x, camera.y, eye, camera.angle, camera.pitch ?? 0].every(Number.isFinite) || Math.abs(camera.pitch ?? 0) > 85) {
      throw new Error("Voxel camera must be finite, with pitch between -85 and 85 degrees");
    }
    if (pose) {
      if (!Array.isArray(pose.pivot) || pose.pivot.length !== 2 || !Array.isArray(pose.position) || pose.position.length !== 2 || ![...pose.pivot, ...pose.position, pose.angle].every(Number.isFinite)) {
        throw new Error("Voxel terrain pose needs finite Y/Z pivot and position pairs and an angle");
      }
      world = validateWorld(pose.world);
      preparedChunks = void 0;
    }
    const materialTextures = world.materials.map((name2) => {
      const texture = textures[name2];
      if (!texture) throw new Error(`Unknown voxel material texture: ${name2}`);
      return texture;
    });
    const sourceStore = chunkStore(world);
    sourceStore?.prepareRenderCells();
    const cells = sourceStore?.renderCells ?? world.cells;
    const sparseStore = sourceStore?.renderCells ? void 0 : sourceStore;
    const origin = { x: camera.x, y: camera.y, z: eye };
    const theta = (pose?.angle ?? 0) * Math.PI / 180, c = Math.cos(theta), s = Math.sin(theta);
    if (pose) {
      const y = origin.y - pose.position[0], z = origin.z - pose.position[1];
      origin.y = pose.pivot[0] + c * y + s * z;
      origin.z = pose.pivot[1] - s * y + c * z;
    }
    const rays = cameraRays(camera, fov, width, height, depth);
    const needsTerrainEntry = origin.x <= 0 || origin.x >= world.width || origin.y <= 0 || origin.y >= world.height || origin.z <= 0 || origin.z >= world.depth;
    const hitOutput = { x: 0, y: 0, z: 0, block: 0, distance: 0, face: 0 };
    const maxDistance = Math.min(Math.hypot(world.width, world.height, world.depth), world.renderDistance ?? Infinity);
    const occupancy = preparedChunks ?? prepareVoxelChunks(world);
    const chunks = (!pose || Math.min(world.width, world.height, world.depth) > 8) && occupancy.count < occupancy.width * occupancy.height * occupancy.depth * 0.6 ? occupancy : void 0;
    const crossings = !pose && !needsTerrainEntry && rays && chunks && world.width <= 256 && world.height <= 256 ? rayCrossings(world, origin, rays, depth) : void 0;
    const visibleTiles = sourceStore && sourceStore.raw.size <= 1024 ? visibleVoxelTiles(sourceStore, origin, ca, sa, cp, sp, c, s, scale, width, height, depth) : void 0;
    const tileWidth = Math.ceil(width / 8);
    const horizon = sky ? (4278190080 | sky.horizon) >>> 0 : 4281608224;
    for (let y = 0; y < height; y++) {
      const tileRow = (y >> 3) * tileWidth;
      const v = (height / 2 - y - 0.5) / height;
      const rz = rays ? rays.rows[y * 2] : sp + cp * v;
      const dz = rays ? rays.rows[y * 2 + 1] : Math.abs(1 / rz);
      for (let x = 0; x < width; x++) {
        const i = y * width + x, r = x * 4;
        const u = (2 * x / width - 1) * scale;
        const rx = rays ? rays.columns[r] : ca * cp - sa * u - ca * sp * v;
        const ry = rays ? rays.columns[r + 1] : sa * cp + ca * u - sa * sp * v;
        const dx = rays ? rays.columns[r + 2] : Math.abs(1 / rx);
        const dy = rays ? rays.columns[r + 3] : Math.abs(1 / ry);
        const localY = pose ? c * ry + s * rz : ry;
        const localZ = pose ? -s * ry + c * rz : rz;
        const hit = occupancy.count === 0 || visibleTiles && !visibleTiles[tileRow + (x >> 3)] ? null : needsTerrainEntry ? traceTerrainPose(world, cells, sparseStore, origin, rx, localY, localZ, maxDistance, hitOutput, chunks) : traceVoxelRay(
          world,
          cells,
          sparseStore,
          origin.x,
          origin.y,
          origin.z,
          rx,
          localY,
          localZ,
          dx,
          pose ? Math.abs(1 / localY) : dy,
          pose ? Math.abs(1 / localZ) : dz,
          maxDistance,
          hitOutput,
          chunks,
          crossings,
          x,
          y
        );
        if (!hit) {
          depth[i] = Infinity;
          if (!preserveBackdrop) {
            buffer[i] = sky && (rz > 0 || sky.below !== void 0) ? skyPixel(sky, rays ? rays.longitudes[x] : Math.atan2(ry, rx), Math.max(-1, Math.min(1, rz)), time) : horizon;
          }
        } else {
          depth[i] = hit.distance;
          const texture = materialTextures[hit.block - 1];
          const pointU = hit.face === 0 ? origin.y + localY * hit.distance : origin.x + rx * hit.distance;
          const pointV = hit.face === 2 ? origin.y + localY * hit.distance : origin.z + localZ * hit.distance;
          const tx = wrappedTexel(pointU, texture.width);
          const ty = wrappedTexel(pointV, texture.height);
          const color = texture.pixels[ty * texture.width + tx];
          const shade3 = hit.face === 0 ? sideShade : frontShade;
          buffer[i] = hit.face === 2 ? (4278190080 | color) >>> 0 : (4278190080 | shade3[color & 255] | shade3[color >>> 8 & 255] << 8 | shade3[color >>> 16 & 255] << 16) >>> 0;
        }
      }
    }
  }

  // src/pixel3d/sidemap.ts
  function getSideMap(name2) {
    const maps = globalThis.__RuneSideMaps;
    const map = maps?.[name2];
    if (!map) throw new Error(`Unknown @SideMap/${name2}`);
    return map;
  }
  function sideLevel(fgNameValue, bgNameValue, optionsValue) {
    if (typeof fgNameValue !== "string" || !fgNameValue) {
      throw new Error("side_level requires a foreground @SideMap name");
    }
    const fg = getSideMap(fgNameValue);
    const bg = typeof bgNameValue === "string" && bgNameValue.length > 0 ? getSideMap(bgNameValue) : void 0;
    const opts = optionsValue && typeof optionsValue === "object" && !Array.isArray(optionsValue) ? optionsValue : {};
    const width = fg.width;
    const height = fg.height;
    const planeY = opts.plane_y ?? fg.planeY ?? 7;
    const depthY = opts.depth_y ?? fg.depthY ?? 20;
    const marginZ = opts.margin_z ?? 4;
    const materials = opts.materials ?? fg.materials;
    if (!Array.isArray(materials) || materials.length === 0) {
      throw new Error(`@SideMap/${fgNameValue} needs materials = [...]`);
    }
    for (const [symbol, entry] of Object.entries(fg.legend)) {
      const center = entry?.center_voxel;
      if (center === void 0) continue;
      if (!Number.isInteger(center) || center < 1 || center > materials.length || !(entry.voxel && entry.voxel > 0) || (entry.depth?.[1] ?? 4) < 2 || entry.boss_door || entry.barrier || entry.hazard) {
        throw new Error(`@SideMap/${fgNameValue} legend ${symbol}: center_voxel needs a valid material and a solid span of at least two tiles`);
      }
    }
    let spawn = { x: 4.5, y: planeY, z: 3, angle: 0, pitch: 0, vz: 0 };
    const world = voxelWorld(width, depthY, height + marginZ, materials, {
      seed: opts.seed ?? 701,
      biome: opts.biome ?? "meadow",
      spawn,
      renderDistance: opts.render_distance ?? 128
    });
    const sceneryRaw = [];
    const entities = [];
    const barriers = [];
    const hazards = [];
    const ladders = [];
    const bossDoors = [];
    const checkpoints = [];
    const pickups = [];
    let boss = null;
    for (let row = 0; row < height; row++) {
      const z = height - 1 - row;
      const line = fg.rows[row];
      let runVoxel = 0;
      let runCenter = 0;
      let runY0 = 0;
      let runYSpan = 0;
      let runStart = 0;
      const flushRun = (endX) => {
        if (runVoxel > 0 && endX > runStart) {
          voxelFill(world, [runStart, runY0, z], [endX - runStart, runYSpan, 1], runVoxel);
          if (runCenter) {
            const centerY = runY0 + Math.floor((runYSpan - 2) / 2);
            voxelFill(world, [runStart, centerY, z], [endX - runStart, 2, 1], runCenter);
          }
        }
        runVoxel = 0;
      };
      for (let x = 0; x < width; x++) {
        const ch = line[x];
        const entry = fg.legend[ch];
        if (!entry) {
          flushRun(x);
          continue;
        }
        if (entry.voxel && entry.voxel > 0 && !entry.boss_door) {
          const y0 = entry.depth ? entry.depth[0] : Math.max(0, Math.floor(planeY) - 2);
          const ySpan = entry.depth ? entry.depth[1] : 4;
          const center = entry.center_voxel ?? 0;
          if (runVoxel === entry.voxel && runY0 === y0 && runYSpan === ySpan && runCenter === center) {
          } else {
            flushRun(x);
            runVoxel = entry.voxel;
            runCenter = center;
            runY0 = y0;
            runYSpan = ySpan;
            runStart = x;
          }
        } else {
          flushRun(x);
        }
        if (entry.spawn) {
          spawn = { x: x + 0.5, y: planeY, z, angle: 0, pitch: 0, vz: 0 };
          world.spawn = spawn;
        }
        if (entry.barrier) {
          const y0 = entry.depth ? entry.depth[0] : Math.max(0, Math.floor(planeY) - 2);
          const ySpan = entry.depth ? entry.depth[1] : 4;
          barriers.push({
            x,
            z,
            y_start: y0,
            y_span: ySpan,
            kind: entry.barrier,
            voxel: entry.voxel ?? 0,
            open: false,
            model: entry.model ?? "",
            tag: entry.tag ?? entry.barrier
          });
        }
        if (entry.hazard) {
          hazards.push({
            x,
            z,
            kind: entry.hazard,
            frozen: false,
            model: entry.model ?? ""
          });
        }
        if (entry.ladder) {
          ladders.push({
            x: x + 0.5,
            y: entry.y ?? planeY,
            z
          });
          if (entry.model) {
            sceneryRaw.push({
              x: x + 0.5,
              y: entry.y ?? planeY,
              z: z + (entry.zOffset ?? 0),
              model: entry.model,
              scale: entry.scale ?? 1,
              angle: entry.angle ?? 0
            });
          }
        }
        if (entry.boss_door) {
          const y0 = entry.depth ? entry.depth[0] : Math.max(0, Math.floor(planeY) - 2);
          const ySpan = entry.depth ? entry.depth[1] : 4;
          bossDoors.push({
            x,
            z,
            y_start: y0,
            y_span: ySpan,
            voxel: entry.voxel ?? 4
          });
          if (entry.model) {
            sceneryRaw.push({
              x: x + 0.5,
              y: entry.y ?? planeY,
              z: z + (entry.zOffset ?? 0),
              model: entry.model,
              scale: entry.scale ?? 1,
              angle: entry.angle ?? 0
            });
          }
        }
        if (entry.checkpoint) {
          checkpoints.push({
            x: x + 0.5,
            y: entry.y ?? planeY,
            z: z + (entry.zOffset ?? 0),
            active: false,
            model: entry.model ?? ""
          });
        }
        if (entry.pickup) {
          pickups.push({
            x: x + 0.5,
            y: entry.y ?? planeY,
            z: z + (entry.zOffset ?? 0.35),
            base: z + (entry.zOffset ?? 0.35),
            kind: entry.pickup,
            model: entry.model ?? "",
            visible: true
          });
        }
        if (entry.entity) {
          const item = {
            x: x + 0.5,
            y: entry.y ?? planeY,
            z: z + (entry.zOffset ?? 0),
            home_x: x + 0.5,
            home_z: z + (entry.zOffset ?? 0),
            kind: entry.entity,
            model: entry.model ?? "",
            hp: entry.hp ?? 3,
            max_hp: entry.hp ?? 3,
            dir: -1,
            cd: 20,
            alive: true,
            visible: true
          };
          if (entry.role === "boss" || entry.entity === "boss") {
            boss = item;
          } else {
            entities.push(item);
          }
        } else if (entry.model && !entry.barrier && !entry.hazard && !entry.ladder && !entry.boss_door && !entry.checkpoint && !entry.pickup) {
          sceneryRaw.push({
            x: x + 0.5,
            y: entry.y ?? planeY,
            z: z + (entry.zOffset ?? 0),
            model: entry.model,
            scale: entry.scale ?? 1,
            angle: entry.angle ?? 0
          });
        }
      }
      flushRun(width);
    }
    if (bg) {
      const xScale = width / Math.max(1, bg.width);
      for (let row = 0; row < bg.height; row++) {
        const z = bg.height - 1 - row;
        const line = bg.rows[row];
        for (let bx = 0; bx < bg.width; bx++) {
          const ch = line[bx];
          const entry = bg.legend[ch];
          if (!entry) continue;
          const wx = Math.floor(bx * xScale);
          if (entry.voxel && entry.voxel > 0 && !entry.boss_door) {
            const y0 = entry.depth ? entry.depth[0] : 0;
            const ySpan = entry.depth ? entry.depth[1] : 2;
            if (wx >= 0 && wx < width && z >= 0 && z < height + marginZ) {
              voxelFill(world, [wx, y0, z], [Math.max(1, Math.min(width - wx, Math.round(xScale))), ySpan, 1], entry.voxel);
            }
          }
          if (entry.model) {
            sceneryRaw.push({
              x: (bx + 0.5) * xScale,
              y: entry.y ?? bg.planeY ?? 2.5,
              z: z + (entry.zOffset ?? 0),
              model: entry.model,
              scale: entry.scale ?? 1,
              angle: entry.angle ?? 0
            });
          }
        }
      }
    }
    return {
      world,
      width,
      height,
      plane_y: planeY,
      spawn,
      scenery: entityGroup(sceneryRaw),
      entities,
      barriers,
      hazards,
      ladders,
      boss_doors: bossDoors,
      checkpoints,
      pickups,
      boss
    };
  }

  // src/effects.ts
  function downloadText(filename, content) {
    if (typeof window === "undefined" || typeof document === "undefined") return;
    const blob = new Blob([content], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  }
  function copyText(text) {
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      navigator.clipboard.writeText(text).catch(() => {
      });
      return;
    }
    if (typeof document === "undefined" || typeof document.execCommand !== "function") return;
    const focused = document.activeElement;
    const input = document.createElement("textarea");
    input.value = text;
    input.readOnly = true;
    input.style.position = "fixed";
    input.style.opacity = "0";
    document.body.appendChild(input);
    try {
      input.select();
      document.execCommand("copy");
    } finally {
      input.remove();
      if (focused instanceof HTMLElement) focused.focus();
    }
  }

  // src/datasource.ts
  var encode2;
  var decode2;
  var codec;
  function loadCodec() {
    return codec ?? (codec = Promise.resolve().then(() => (init_dist(), dist_exports)).then((module) => {
      encode2 = module.encode;
      decode2 = module.decode;
    }));
  }
  var MAX_PACKET = 8 * 1024 * 1024;
  var MAX_PAGE = 4 * 1024 * 1024;
  var MAX_VALUE = 1024 * 1024;
  var own = (value, key2) => Object.prototype.hasOwnProperty.call(value, key2);
  var CHANGES = "$changes";
  var MAX_SEQUENCE = 18446744073709551615n;
  var databases = /* @__PURE__ */ new Map();
  var listeners = /* @__PURE__ */ new Map();
  var channels = /* @__PURE__ */ new Map();
  var definitions = {};
  var tokens = /* @__PURE__ */ new Map();
  function check(ok, message) {
    if (!ok) throw new Error(message);
  }
  function jsonValue(value, depth = 0) {
    check(depth <= 100, "JSON nesting exceeds 100");
    if (value === null || typeof value === "string" || typeof value === "boolean") return;
    if (typeof value === "number") {
      check(Number.isFinite(value), "JSON values must be finite");
      check(!Number.isInteger(value) || Number.isSafeInteger(value), "integer exceeds portable browser precision");
      return;
    }
    check(value && typeof value === "object" && (Array.isArray(value) || Object.getPrototypeOf(value) === Object.prototype || Object.getPrototypeOf(value) === null), "storage accepts JSON values only");
    for (const item of Object.values(value)) jsonValue(item, depth + 1);
  }
  function unpack(bytes) {
    const value = decode2(bytes);
    jsonValue(value);
    return value;
  }
  function utf82(value) {
    return new TextEncoder().encode(value).buffer;
  }
  function name(value) {
    check(typeof value === "string" && value.length > 0 && utf82(value).byteLength <= 256 && !value.includes("\0"), "invalid name (1..256 UTF-8 bytes required)");
  }
  function key(value) {
    check(typeof value === "string" && utf82(value).byteLength <= 4096, "key exceeds 4096 bytes");
  }
  function cursor(value) {
    check(typeof value === "string" && /^\d+$/.test(value), "invalid cursor");
    const n = BigInt(value);
    check(n <= MAX_SEQUENCE, "invalid cursor");
    return n;
  }
  function padded(value) {
    return cursor(value).toString().padStart(20, "0");
  }
  function next(value) {
    const n = cursor(value) + 1n;
    check(n <= MAX_SEQUENCE, "sequence counter exhausted");
    return n.toString();
  }
  function request(value) {
    return new Promise((resolve2, reject) => {
      value.onsuccess = () => resolve2(value.result);
      value.onerror = () => reject(value.error);
    });
  }
  function finished(tx) {
    return new Promise((resolve2, reject) => {
      tx.oncomplete = () => resolve2();
      tx.onabort = () => reject(tx.error ?? new Error("storage transaction aborted"));
      tx.onerror = () => {
      };
    });
  }
  function wake(database) {
    for (const listener of listeners.get(database) ?? []) listener();
  }
  function notify(database) {
    wake(database);
    channels.get(database)?.postMessage("commit");
  }
  function open(database) {
    name(database);
    let db = databases.get(database);
    if (!db) {
      check(typeof indexedDB !== "undefined", "IndexedDB is unavailable in this host");
      check(databases.size < 64, "host limit of 64 open databases reached");
      db = new Promise((resolve2, reject) => {
        const opening = indexedDB.open(`rune-db:${database}`, 1);
        opening.onupgradeneeded = () => {
          for (const table of ["records", "events", "meta"]) opening.result.createObjectStore(table);
        };
        opening.onerror = () => reject(opening.error);
        opening.onblocked = () => reject(new Error("IndexedDB upgrade blocked by another tab"));
        opening.onsuccess = () => {
          const db2 = opening.result;
          db2.onversionchange = () => {
            db2.close();
            databases.delete(database);
          };
          if (typeof window !== "undefined" && typeof BroadcastChannel !== "undefined" && !channels.has(database)) {
            const channel = new BroadcastChannel(`rune-db:${database}`);
            channel.onmessage = () => wake(database);
            channels.set(database, channel);
          }
          resolve2(db2);
        };
      });
      databases.set(database, db);
      db.catch(() => databases.delete(database));
    }
    return db;
  }
  function packedValue(value) {
    const bytes = encode2(value);
    check(bytes.length <= MAX_VALUE, "value exceeds 1 MiB");
    return bytes;
  }
  function numericAdd(a, b) {
    check(typeof a === "number" && typeof b === "number", "increment requires numeric operands");
    const value = a + b;
    check(Number.isFinite(value), "numeric overflow");
    check(!Number.isInteger(value) || Number.isSafeInteger(value), "integer exceeds portable browser precision");
    return value;
  }
  function increment(record, path, by) {
    check(Array.isArray(path) && path.length <= 32, "mutation path exceeds 32 segments");
    const box = { value: record };
    let parent2 = box, property = "value";
    for (const segment of path) {
      parent2 = parent2[property];
      check(parent2 != null, "mutation target not found");
      if (typeof segment === "string") {
        check(!Array.isArray(parent2) && own(parent2, segment), "mutation target not found");
        property = segment;
      } else if (Number.isInteger(segment) && segment >= 0) {
        check(Array.isArray(parent2) && segment < parent2.length, "mutation target not found");
        property = segment;
      } else {
        check(segment && typeof segment.field === "string" && Array.isArray(parent2), "invalid selector");
        property = parent2.findIndex((v) => v && own(v, segment.field) && JSON.stringify(v[segment.field]) === JSON.stringify(segment.equals));
        check(property !== -1, "mutation target not found");
      }
    }
    parent2[property] = numericAdd(parent2[property], by);
    return { value: box.value, changed: parent2[property] };
  }
  function validate2(packet) {
    const fields2 = {
      get: ["collection", "key"],
      get_many: ["collection", "keys"],
      scan: ["collection", "prefix", "after", "limit"],
      put: ["collection", "key", "value", "expected"],
      delete: ["collection", "key", "expected"],
      increment: ["collection", "key", "path", "by", "expected"],
      append: ["stream", "kind", "value"],
      read: ["stream", "after", "limit", "wait_ms"],
      batch: ["operations"]
    };
    check(packet && typeof packet === "object" && own(fields2, packet.op), "unknown storage operation");
    for (const field2 of Object.keys(packet)) check(field2 === "op" || fields2[packet.op].includes(field2), `unknown packet field: ${field2}`);
    if (["get", "get_many", "scan", "put", "delete", "increment"].includes(packet.op)) name(packet.collection);
    if (["get", "put", "delete", "increment"].includes(packet.op)) key(packet.key);
    if (packet.op === "get_many") {
      check(Array.isArray(packet.keys) && packet.keys.length >= 1 && packet.keys.length <= 256, "get_many requires 1..256 keys");
      packet.keys.forEach(key);
    }
    if (["put", "append"].includes(packet.op)) {
      check(own(packet, "value"), "value required");
      packedValue(packet.value);
    }
    if (packet.op === "increment") check(typeof packet.by === "number" && Number.isFinite(packet.by), "increment must be numeric");
    if (packet.expected != null) cursor(packet.expected);
    if (["scan", "read"].includes(packet.op)) check(Number.isInteger(packet.limit ?? 100) && (packet.limit ?? 100) >= 1 && (packet.limit ?? 100) <= 1e3, "limit must be 1..1000");
    if (packet.op === "read") {
      name(packet.stream);
      cursor(packet.after ?? "0");
      check(Number.isInteger(packet.wait_ms ?? 0) && (packet.wait_ms ?? 0) >= 0 && (packet.wait_ms ?? 0) <= 3e4, "wait_ms exceeds 30000");
    }
    if (packet.op === "scan") {
      key(packet.prefix ?? "");
      if (packet.after != null) {
        key(packet.after);
        check(packet.after.startsWith(packet.prefix ?? ""), "scan cursor does not match prefix");
      }
    }
    if (packet.op === "append") {
      name(packet.stream);
      name(packet.kind);
      check(packet.stream !== CHANGES, "$changes is reserved");
    }
    if (packet.op === "batch") {
      check(Array.isArray(packet.operations) && packet.operations.length > 0 && packet.operations.length <= 256, "batch requires 1..256 mutations");
      for (const op of packet.operations) {
        check(["put", "delete", "increment", "append"].includes(op.op), "batch accepts only mutations");
        validate2(op);
      }
    }
  }
  async function page(store, range, match, limit) {
    return new Promise((resolve2, reject) => {
      const values = [];
      let size = 0;
      const opening = store.openCursor(range);
      opening.onerror = () => reject(opening.error);
      opening.onsuccess = () => {
        const cursor2 = opening.result;
        if (!cursor2 || !match(cursor2.key)) {
          resolve2({ values, more: false });
          return;
        }
        const bytes = cursor2.value;
        if (values.length === limit || values.length > 0 && size + bytes.length > MAX_PAGE) {
          resolve2({ values, more: true });
          return;
        }
        values.push(unpack(bytes));
        size += bytes.length;
        cursor2.continue();
      };
    });
  }
  async function local(database, packet) {
    const db = await open(database);
    const read = ["get", "get_many", "scan", "read"].includes(packet.op);
    const tx = db.transaction(read ? [packet.op === "read" ? "events" : "records"] : ["records", "events", "meta"], read ? "readonly" : "readwrite", read ? void 0 : { durability: "strict" });
    const done = finished(tx);
    done.catch(() => {
    });
    const records = () => tx.objectStore("records");
    const events = () => tx.objectStore("events");
    const meta = () => tx.objectStore("meta");
    const recordKey = (op) => [op.collection, utf82(op.key)];
    try {
      let result;
      if (packet.op === "get") {
        const value = await request(records().get(recordKey(packet)));
        result = value == null ? null : unpack(value);
      } else if (packet.op === "get_many") {
        result = [];
        let size = 3;
        for (const key2 of packet.keys) {
          const value = await request(records().get([packet.collection, utf82(key2)]));
          size += value?.length ?? 1;
          check(size <= MAX_PAGE, "get_many response exceeds 4 MiB");
          result.push(value == null ? null : unpack(value));
        }
      } else if (packet.op === "scan") {
        const prefix = packet.prefix ?? "", start = packet.after ?? prefix;
        const resultPage = await page(records(), IDBKeyRange.lowerBound([packet.collection, utf82(start)], packet.after != null), (k) => {
          const [collection, key2] = k;
          return collection === packet.collection && new TextDecoder().decode(key2).startsWith(prefix);
        }, packet.limit ?? 100);
        result = { items: resultPage.values, next: resultPage.more ? resultPage.values[resultPage.values.length - 1]?.key ?? null : null };
      } else if (packet.op === "read") {
        const after = packet.after ?? "0";
        const resultPage = await page(events(), IDBKeyRange.lowerBound([packet.stream, padded(after)], true), (k) => k[0] === packet.stream, packet.limit ?? 100);
        result = { events: resultPage.values, next: resultPage.values[resultPage.values.length - 1]?.sequence ?? after };
      } else {
        const commit = next(await request(meta().get("commit")) ?? "0");
        const operations = packet.op === "batch" ? packet.operations : [packet];
        const results = [];
        const append = async (stream, kind, value) => {
          const sequence = next(await request(meta().get(`stream:${stream}`)) ?? "0");
          const event = { stream, sequence, commit, kind, value };
          await request(events().put(encode2(event), [stream, padded(sequence)]));
          await request(meta().put(sequence, `stream:${stream}`));
          return event;
        };
        for (const op of operations) {
          if (op.op === "append") {
            results.push(await append(op.stream, op.kind, op.value));
            continue;
          }
          const bytes = await request(records().get(recordKey(op)));
          const current = bytes == null ? null : unpack(bytes);
          if (op.expected != null) check((current?.revision ?? "0") === op.expected, `conflict: expected revision ${op.expected}, found ${current?.revision ?? "0"}`);
          let value = op.value, patch = null;
          if (op.op === "increment") {
            check(current, "mutation record not found");
            const changed = increment(current.value, op.path ?? [], op.by);
            value = changed.value;
            patch = { path: op.path ?? [], by: op.by, value: changed.changed };
          }
          let receipt;
          if (op.op === "delete") {
            await request(records().delete(recordKey(op)));
            receipt = { key: op.key, deleted: current != null, revision: commit };
          } else {
            packedValue(value);
            const record = { key: op.key, value, revision: commit };
            await request(records().put(encode2(record), recordKey(op)));
            receipt = op.op === "increment" ? { key: op.key, revision: commit, patch } : record;
          }
          const change = op.op === "increment" ? { collection: op.collection, key: op.key, revision: commit, patch } : { collection: op.collection, key: op.key, record: receipt };
          await append(CHANGES, op.op, change);
          results.push(receipt);
        }
        result = { commit, results };
        check(new TextEncoder().encode(JSON.stringify(result)).length <= MAX_PACKET - 256, "commit response exceeds 8 MiB");
        await request(meta().put(commit, "commit"));
      }
      await done;
      if (!read) notify(database);
      return result;
    } catch (error) {
      try {
        tx.abort();
      } catch {
      }
      await done.catch(() => {
      });
      throw error;
    }
  }
  function resolve(source, seen = /* @__PURE__ */ new Set()) {
    check(!seen.has(source), "datasource cycle");
    seen.add(source);
    const config = definitions[source];
    check(config, `unknown datasource: ${source}`);
    check(["rune-db", "vect-event"].includes(config.type), "unsupported storage provider");
    if (config.type === "vect-event" && config.mode !== "remote") {
      check(config.store, "vect-event requires store");
      const parent2 = resolve(config.store, seen);
      check(!parent2.eventsOnly, "vect-event store must be rune-db");
      return { config: parent2.config, eventsOnly: true };
    }
    check(config.mode == null || ["embedded", "remote"].includes(config.mode), "invalid datasource mode");
    const database = config.database ?? source;
    if (config.mode !== "remote") check(/^[A-Za-z0-9_-]{1,128}$/.test(database), "database name must contain only letters, numbers, _ or -");
    return { config: { ...config, database }, eventsOnly: config.type === "vect-event" };
  }
  function eventsOnly(packet) {
    return ["append", "read"].includes(packet.op) || packet.op === "batch" && packet.operations.every(eventsOnly);
  }
  async function requestDataSource(source, packet, options = {}) {
    const { config, eventsOnly: restricted } = resolve(source);
    if (options.kind) check(restricted === (options.kind === "events"), "use db with rune-db and events with vect-event");
    check(config.mode === "remote" ? typeof fetch !== "undefined" : typeof indexedDB !== "undefined", "This host does not provide the requested datasource adapter");
    await loadCodec();
    jsonValue(packet);
    const bytes = encode2(packet);
    check(bytes.length <= MAX_PACKET, "packet exceeds 8 MiB");
    packet = decode2(bytes);
    validate2(packet);
    check(!restricted || eventsOnly(packet), "vect-event accepts only event operations");
    if (config.mode === "remote") {
      check(config.endpoint, "remote datasource requires endpoint");
      const url = new URL(config.endpoint, typeof location !== "undefined" ? location.href : void 0);
      check(["http:", "https:"].includes(url.protocol) && !url.username && !url.password && !url.search && !url.hash, "invalid storage endpoint");
      const headers = { "content-type": "application/msgpack", accept: "application/msgpack" };
      const token = tokens.get(source);
      if (token) headers.authorization = `Bearer ${token}`;
      const timeout = new AbortController();
      const timer = setTimeout(() => timeout.abort(), 4e4);
      const abort = () => timeout.abort();
      options.signal?.addEventListener("abort", abort, { once: true });
      try {
        if (options.signal?.aborted) timeout.abort();
        const response = await fetch(url.href.replace(/\/$/, "") + "/v1/execute", { method: "POST", headers, body: bytes, signal: timeout.signal, redirect: "error" });
        const reader = response.body?.getReader();
        check(reader, "storage response has no body");
        const chunks = [];
        let length = 0;
        while (true) {
          const { done, value } = await reader.read();
          if (done) break;
          length += value.length;
          if (length > MAX_PACKET) {
            await reader.cancel();
            throw new Error("storage response exceeds 8 MiB");
          }
          chunks.push(value);
        }
        const body = new Uint8Array(length);
        let offset = 0;
        for (const chunk of chunks) {
          body.set(chunk, offset);
          offset += chunk.length;
        }
        const reply = response.headers.get("content-type")?.startsWith("application/msgpack") ? unpack(body) : JSON.parse(new TextDecoder().decode(body));
        check(response.ok && reply.ok, reply.error?.message ?? "storage request failed");
        return reply.data;
      } finally {
        clearTimeout(timer);
        options.signal?.removeEventListener("abort", abort);
      }
    }
    const database = config.database;
    const deadline = Date.now() + (packet.op === "read" ? packet.wait_ms ?? 0 : 0);
    do {
      if (options.signal?.aborted) throw new Error("storage request aborted");
      let cleanup = () => {
      };
      const changed = new Promise((resolve2) => {
        const set = listeners.get(database) ?? /* @__PURE__ */ new Set();
        listeners.set(database, set);
        const wake2 = () => {
          cleanup();
          resolve2();
        };
        const timer = setTimeout(wake2, Math.max(0, Math.min(200, deadline - Date.now())));
        cleanup = () => {
          clearTimeout(timer);
          set.delete(wake2);
          options.signal?.removeEventListener("abort", wake2);
        };
        set.add(wake2);
        options.signal?.addEventListener("abort", wake2, { once: true });
      });
      const result = await local(database, packet).catch((error) => {
        cleanup();
        throw error;
      });
      if (packet.op !== "read" || result.events.length || Date.now() >= deadline) {
        cleanup();
        return result;
      }
      await changed;
    } while (true);
  }

  // src/audio_preview.ts
  var scheduleIntervalMs = 20;
  var scheduleAhead = 0.15;
  var minimumLeadTime = 5e-3;
  var AudioPreview = class {
    constructor() {
      this.bus = null;
      this.channels = /* @__PURE__ */ new Map();
      this.loopChannels = /* @__PURE__ */ new Map();
      this.muted = /* @__PURE__ */ new Set();
      this.held = /* @__PURE__ */ new Map();
      this.origin = 0;
      this.scheduled = 0;
      this.frame = 0;
      this.outputGain = 1;
      this.bpm = 120;
      this.scopeId = "";
      this.effectsKey = "";
      document.addEventListener("visibilitychange", () => {
        if (document.hidden) this.suspend();
      });
      window.addEventListener("pagehide", () => this.suspend());
      window.addEventListener("blur", () => {
        this.releaseAll();
        this.suspended?.("blur");
      });
    }
    onSuspend(callback) {
      this.suspended = callback;
    }
    suspend() {
      this.stop();
      this.suspended?.("hidden");
    }
    configure(effects, bpm, gain, scopeId = "", start) {
      const audio = getAudioContext();
      if (!audio) return;
      this.scopeId = scopeId;
      this.bpm = bpm;
      this.outputGain = Math.max(0, Math.min(Number.isFinite(gain) ? gain : 1, 1));
      if (!this.analyser) {
        this.analyser = audio.createAnalyser();
        this.analyser.fftSize = 1024;
        this.input = audio.createGain();
        const limiter = audio.createDynamicsCompressor();
        this.analyser.connect(limiter);
        limiter.connect(audio.destination);
      }
      const input = this.input;
      input.gain.value = this.outputGain;
      const key2 = JSON.stringify([effects, bpm]);
      if (key2 !== this.effectsKey || start !== void 0) {
        input.disconnect();
        this.bus?.cleanup();
        this.bus = buildMusicEffectsBus(audio, { effects }, ["lead"], this.analyser, { start: start ?? audio.currentTime, bpm });
        input.connect(this.bus?.channelGains.lead ?? this.analyser);
        this.effectsKey = key2;
      }
      if (scopeId && !this.frame) this.paint();
    }
    output(audio, channel, loop) {
      if (!this.input) this.configure({}, 120, this.outputGain);
      const mixer = loop ? this.loopChannels : this.channels;
      let out = mixer.get(channel);
      if (!out) {
        out = audio.createGain();
        out.connect(this.input);
        mixer.set(channel, out);
      }
      return out;
    }
    mute(channels2) {
      this.muted = new Set(channels2);
      for (const [name2, gain] of [...this.channels, ...this.loopChannels]) {
        gain.gain.setTargetAtTime(this.muted.has(name2) ? 0 : 1, gain.context.currentTime, 5e-3);
      }
    }
    hit(audio, note, time, gate, loop = false) {
      if (this.muted.has(note.channel)) return;
      validateVoice(note.voice);
      playModeledVoice(audio, note.voice, parseNoteToFreq(note.pitch), time, gate, this.output(audio, note.channel, loop), 1, this.bpm);
    }
    note(note, gate) {
      const audio = getAudioContext();
      if (audio) this.hit(audio, note, audio.currentTime, gate);
    }
    hold(id, note) {
      if (this.held.has(id) || this.muted.has(note.channel)) return;
      const audio = getAudioContext();
      if (!audio) return;
      validateVoice(note.voice);
      this.held.set(id, holdModeledVoice(audio, note.voice, parseNoteToFreq(note.pitch), this.output(audio, note.channel, false), 0.42, this.bpm));
    }
    release(id) {
      this.held.get(id)?.();
      this.held.delete(id);
    }
    releaseAll() {
      for (const id of this.held.keys()) this.release(id);
    }
    play(sequence, stepChanged) {
      this.stopLoop();
      const audio = getAudioContext();
      if (!audio || !sequence.steps.length || !Number.isFinite(sequence.bpm) || sequence.bpm <= 0) return;
      const stepDurationOf = (seq) => {
        const stepsPerBar = Number.isFinite(seq.steps_per_bar) && seq.steps_per_bar > 0 ? seq.steps_per_bar : 16;
        return 240 / seq.bpm / stepsPerBar;
      };
      this.origin = audio.currentTime + 0.055;
      this.configure(sequence.effects, sequence.bpm, sequence.gain, sequence.scope ?? this.scopeId, this.origin);
      this.sequence = sequence;
      this.scheduled = 0;
      const tick = () => {
        const active2 = this.sequence;
        if (!active2 || !active2.steps.length) return;
        const duration = stepDurationOf(active2);
        const now = audio.currentTime;
        this.scheduled = Math.max(this.scheduled, Math.ceil((now + minimumLeadTime - this.origin) / duration));
        while (this.origin + this.scheduled * duration < now + scheduleAhead) {
          const notes = active2.steps[this.scheduled % active2.steps.length];
          const time = this.origin + this.scheduled++ * duration;
          for (const note of notes) this.hit(audio, note, time, duration * Math.max(1, Number(note.steps) || 1), true);
        }
      };
      tick();
      this.timer = setInterval(tick, scheduleIntervalMs);
      if (!sequence.clock && !stepChanged) return;
      const style = document.documentElement.style;
      let prior = -2;
      let priorSteps = -1;
      const paintClock = () => {
        const active2 = this.sequence;
        if (!active2 || !active2.steps.length) return;
        const duration = stepDurationOf(active2);
        const at = audioPresentationTime(audio);
        const position = Math.floor((at - this.origin) / duration);
        const step = position < 0 ? -1 : position % active2.steps.length;
        const voiceLfo = active2.steps[step]?.find((note) => note.voice.effects?.filter.lfo)?.voice.effects?.filter.lfo;
        const stepStart = this.origin + position * duration;
        const phase = this.bus?.filterPhase?.(at) ?? (voiceLfo ? (at - stepStart) * filterLfoRate(voiceLfo, active2.bpm) % 1 : void 0);
        this.clockFrame = requestAnimationFrame(paintClock);
        if (sequence.clock) {
          if (step !== prior || active2.steps.length !== priorSteps) {
            style.setProperty("--audio-preview-playing", step < 0 ? "0" : "1");
            style.setProperty("--audio-preview-step", String(Math.max(0, step)));
            style.setProperty("--audio-preview-steps", String(active2.steps.length));
          }
          if (phase !== void 0) style.setProperty("--audio-preview-phase", String(phase));
        }
        if (step !== prior || active2.steps.length !== priorSteps) {
          prior = step;
          priorSteps = active2.steps.length;
          stepChanged?.(step, phase);
        }
      };
      this.clockFrame = requestAnimationFrame(paintClock);
    }
    updateSteps(steps, stepsPerBar) {
      if (!this.sequence || !steps.length) return;
      if (stepsPerBar !== void 0 && Number.isFinite(stepsPerBar) && stepsPerBar > 0) {
        const oldStepsPerBar = Number.isFinite(this.sequence.steps_per_bar) && this.sequence.steps_per_bar > 0 ? this.sequence.steps_per_bar : 16;
        const oldDuration = 240 / this.sequence.bpm / oldStepsPerBar;
        const newDuration = 240 / this.sequence.bpm / stepsPerBar;
        const scheduledTime = this.origin + this.scheduled * oldDuration;
        this.sequence.steps = steps;
        this.sequence.steps_per_bar = stepsPerBar;
        this.scheduled = Math.max(0, Math.ceil((scheduledTime - this.origin - 1e-6) / newDuration));
      } else if (steps.length === this.sequence.steps.length) {
        this.sequence.steps = steps;
      }
    }
    stopLoop() {
      if (this.timer !== void 0) clearInterval(this.timer);
      this.timer = void 0;
      if (this.clockFrame !== void 0) cancelAnimationFrame(this.clockFrame);
      this.clockFrame = void 0;
      if (this.sequence?.clock) {
        const style = document.documentElement.style;
        style.removeProperty("--audio-preview-playing");
        style.removeProperty("--audio-preview-step");
        style.removeProperty("--audio-preview-steps");
        style.removeProperty("--audio-preview-phase");
      }
      this.sequence = void 0;
      for (const channel of this.loopChannels.values()) channel.disconnect();
      this.loopChannels.clear();
    }
    stop() {
      this.releaseAll();
      this.stopLoop();
      for (const channel of this.channels.values()) channel.disconnect();
      this.channels.clear();
      this.muted.clear();
      this.effectsKey = "";
      this.bus?.cleanup();
      this.bus = null;
      this.input?.disconnect();
      if (this.frame) cancelAnimationFrame(this.frame);
      this.frame = 0;
    }
    paint() {
      const analyser = this.analyser;
      const samples = new Float32Array(analyser.fftSize);
      const draw = () => {
        const canvas = document.getElementById(this.scopeId);
        if (!(canvas instanceof HTMLCanvasElement)) {
          this.frame = 0;
          return;
        }
        const context = canvas.getContext("2d");
        const width = canvas.width;
        const height = canvas.height;
        analyser.getFloatTimeDomainData(samples);
        if (context) {
          const begin = Math.max(0, samples.findIndex((value, i) => i > 0 && samples[i - 1] < 0 && value >= 0));
          context.clearRect(0, 0, width, height);
          context.beginPath();
          context.strokeStyle = getComputedStyle(canvas).color;
          for (let x = 0; x < width; x++) {
            const y = height / 2 - samples[(begin + Math.floor(x / width * 450)) % samples.length] * height / 2;
            if (x === 0) context.moveTo(x, y);
            else context.lineTo(x, y);
          }
          context.stroke();
        }
        this.frame = requestAnimationFrame(draw);
      };
      this.frame = requestAnimationFrame(draw);
    }
  };

  // src/webllm.ts
  var DEFAULT_WEBLLM_MODEL = "Qwen2.5-1.5B-Instruct-q4f16_1-MLC";
  var DEFAULT_WEBLLM_MODULE_URL = "https://cdn.jsdelivr.net/npm/@mlc-ai/web-llm@0.2.79/+esm";
  var INSTALLED_REGISTRY_KEY = "vectrune:webllm:installed";
  var installedKey = (model) => `vectrune:webllm:installed:${model}`;
  function readInstalledModels() {
    try {
      if (typeof localStorage === "undefined") return [];
      const list = [];
      const raw = localStorage.getItem(INSTALLED_REGISTRY_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) {
          for (const item of parsed) {
            if (typeof item === "string" && item && !list.includes(item)) list.push(item);
          }
        }
      }
      return list;
    } catch {
      return [];
    }
  }
  function writeInstalledModels(models) {
    try {
      if (typeof localStorage === "undefined") return;
      localStorage.setItem(INSTALLED_REGISTRY_KEY, JSON.stringify(models));
    } catch {
    }
  }
  function readFlag(model) {
    try {
      if (typeof localStorage === "undefined") return false;
      return localStorage.getItem(installedKey(model)) === "1" || readInstalledModels().includes(model);
    } catch {
      return false;
    }
  }
  function writeFlag(model, value) {
    try {
      if (typeof localStorage === "undefined") return;
      const list = readInstalledModels();
      if (value) {
        localStorage.setItem(installedKey(model), "1");
        if (!list.includes(model)) writeInstalledModels([...list, model]);
      } else {
        localStorage.removeItem(installedKey(model));
        writeInstalledModels(list.filter((m) => m !== model));
      }
    } catch {
    }
  }
  function parseSchema(schema) {
    if (schema == null) return void 0;
    if (typeof schema === "string") {
      const trimmed = schema.trim();
      if (!trimmed) return void 0;
      JSON.parse(trimmed);
      return trimmed;
    }
    return JSON.stringify(schema);
  }
  var WebLlm = class {
    constructor(backend) {
      this.backend = backend;
      this.config = {};
      this.engine = null;
      this.installing = null;
      this.generation = 0;
      this.run = 0;
      this.busy = false;
      this.state = "not_installed";
      this.subscribers = /* @__PURE__ */ new Map();
    }
    get model() {
      return this.activeModel ?? this.config.model ?? DEFAULT_WEBLLM_MODEL;
    }
    get status() {
      return this.state;
    }
    get installedModels() {
      const list = readInstalledModels();
      if (readFlag(this.model) && !list.includes(this.model)) list.push(this.model);
      return list;
    }
    /**
     * Register handlers under a key (one subscription per key; re-subscribing replaces it).
     * The current status is delivered immediately. Returns an unsubscribe function.
     */
    subscribe(key2, handlers) {
      this.subscribers.set(key2, handlers);
      handlers.status?.([this.state, this.model, this.config.size_mb ?? 0, this.installedModels]);
      return () => {
        if (this.subscribers.get(key2) === handlers) this.subscribers.delete(key2);
      };
    }
    configure(config) {
      this.config = config ?? {};
      this.activeModel = void 0;
      this.engine = null;
      this.installing = null;
      this.generation++;
      this.run++;
      this.busy = false;
      this.requester = void 0;
      this.setStatus(!this.backend.isSupported() ? "unsupported" : readFlag(this.model) ? "installed" : "not_installed");
    }
    emit(name2, args) {
      const targeted = this.requester !== void 0 && (name2 === "token" || name2 === "done" || name2 === "error" && this.busy);
      for (const [key2, handlers] of [...this.subscribers.entries()]) {
        if (targeted && key2 !== this.requester) continue;
        handlers[name2]?.(args);
      }
    }
    setStatus(status) {
      this.state = status;
      this.emit("status", [status, this.model, this.config.size_mb ?? 0, this.installedModels]);
    }
    fail(error) {
      const message = error instanceof Error ? error.message : String(error);
      this.setStatus("error");
      this.emit("error", [message]);
    }
    /** Switch the active model ID without downloading it yet. */
    async select(modelId) {
      const next2 = String(modelId || "").trim();
      if (!next2 || next2 === this.model) return;
      this.generation++;
      this.run++;
      this.busy = false;
      this.requester = void 0;
      const engine = this.engine;
      this.engine = null;
      this.installing = null;
      this.activeModel = next2;
      try {
        await engine?.unload?.();
      } catch {
      }
      this.setStatus(!this.backend.isSupported() ? "unsupported" : readFlag(this.model) ? "installed" : "not_installed");
    }
    /** Download (first use) and load the active or specified model. Resolves when ready. */
    async install(modelId) {
      const requested = typeof modelId === "string" ? modelId.trim() : "";
      if (requested && requested !== this.model) {
        await this.select(requested);
      }
      if (this.engine) {
        if (this.state === "error") this.setStatus("ready");
        return;
      }
      if (this.installing) return this.installing;
      if (!this.backend.isSupported()) {
        this.setStatus("unsupported");
        this.emit("error", ["WebGPU is not available in this browser."]);
        return;
      }
      const targetModel = this.model;
      const cached = readFlag(targetModel);
      const epoch = this.generation;
      this.setStatus(cached ? "loading" : "downloading");
      this.installing = (async () => {
        try {
          const engine = await this.backend.createEngine(targetModel, (fraction, text) => {
            if (epoch === this.generation) this.emit("progress", [Math.max(0, Math.min(1, fraction)), text]);
          });
          if (epoch !== this.generation) {
            void engine.unload?.();
            return;
          }
          this.engine = engine;
          writeFlag(targetModel, true);
          this.setStatus("ready");
        } catch (error) {
          if (epoch === this.generation) this.fail(error);
        } finally {
          if (epoch === this.generation) this.installing = null;
        }
      })();
      return this.installing;
    }
    async generate(prompt, options = {}, requester) {
      if (this.busy) {
        this.emit("error", ["A generation is already running."]);
        return;
      }
      if (!this.engine && !this.backend.isSupported()) {
        this.setStatus("unsupported");
        this.emit("error", ["WebGPU is not available in this browser."]);
        return;
      }
      this.busy = true;
      this.requester = requester;
      const id = ++this.run;
      await this.install();
      const engine = this.engine;
      if (id !== this.run) return;
      if (!engine) {
        this.busy = false;
        this.requester = void 0;
        return;
      }
      this.setStatus("generating");
      let text = "";
      try {
        const messages = [];
        if (options.system) messages.push({ role: "system", content: options.system });
        if (Array.isArray(options.messages) && options.messages.length > 0) {
          for (const msg of options.messages) {
            if (msg && typeof msg.role === "string" && typeof msg.content === "string") {
              messages.push({ role: msg.role, content: msg.content });
            }
          }
          if (prompt) messages.push({ role: "user", content: prompt });
        } else {
          messages.push({ role: "user", content: prompt });
        }
        const schema = parseSchema(options.schema);
        const request2 = {
          messages,
          stream: true,
          max_tokens: options.max_tokens ?? 1024,
          temperature: options.temperature ?? 0.6
        };
        if (schema) request2.response_format = { type: "json_object", schema };
        const stream = await engine.chat.completions.create(request2);
        for await (const chunk of stream) {
          if (id !== this.run) return;
          const delta = chunk?.choices?.[0]?.delta?.content ?? "";
          if (!delta) continue;
          text += delta;
          this.emit("token", [delta, text]);
        }
        if (id !== this.run) return;
        this.setStatus("ready");
        this.emit("done", [text]);
        this.busy = false;
        this.requester = void 0;
      } catch (error) {
        if (id === this.run) {
          this.fail(error);
          this.busy = false;
          this.requester = void 0;
        }
      }
    }
    cancel() {
      if (!this.busy) return;
      this.run++;
      this.busy = false;
      this.requester = void 0;
      try {
        this.engine?.interruptGenerate?.();
      } catch {
      }
      this.setStatus(this.engine ? "ready" : this.state === "error" ? "error" : "not_installed");
    }
    async remove(modelId) {
      const target = typeof modelId === "string" && modelId.trim() ? modelId.trim() : this.model;
      const removingActive = target === this.model;
      if (removingActive) {
        this.generation++;
        this.run++;
        this.busy = false;
        this.requester = void 0;
        const engine = this.engine;
        this.engine = null;
        this.installing = null;
        try {
          await engine?.unload?.();
          await this.backend.removeModel(target);
        } catch (error) {
          this.fail(error);
          return;
        }
        writeFlag(target, false);
        this.setStatus(this.backend.isSupported() ? "not_installed" : "unsupported");
        return;
      }
      try {
        await this.backend.removeModel(target);
      } catch (error) {
        this.fail(error);
        return;
      }
      writeFlag(target, false);
      this.setStatus(this.state);
    }
  };
  function checkModuleUrl(url) {
    const parsed = new URL(url, typeof location === "undefined" ? "https://localhost/" : location.href);
    if (parsed.protocol !== "https:" && !(parsed.protocol === "http:" && parsed.hostname === "localhost")) {
      throw new Error("@WebLLM module_url must use https");
    }
    return parsed.href;
  }
  function createBrowserBackend(getModuleUrl) {
    let module = null;
    let loadedFrom = "";
    const load = () => {
      const url = checkModuleUrl(getModuleUrl() ?? DEFAULT_WEBLLM_MODULE_URL);
      if (!module || loadedFrom !== url) {
        loadedFrom = url;
        module = import(
          /* @vite-ignore */
          url
        );
      }
      return module;
    };
    return {
      isSupported: () => typeof navigator !== "undefined" && "gpu" in navigator,
      async createEngine(model, onProgress) {
        const webllm = await load();
        const initProgressCallback = (report2) => onProgress(report2.progress ?? 0, report2.text ?? "");
        if (typeof Worker !== "undefined" && typeof Blob !== "undefined") {
          const source = `import { WebWorkerMLCEngineHandler } from ${JSON.stringify(loadedFrom)};
const handler = new WebWorkerMLCEngineHandler();
self.onmessage = (message) => handler.onmessage(message);
`;
          const workerUrl = URL.createObjectURL(new Blob([source], { type: "text/javascript" }));
          try {
            return await webllm.CreateWebWorkerMLCEngine(new Worker(workerUrl, { type: "module" }), model, { initProgressCallback });
          } catch (error) {
            if (typeof webllm.CreateMLCEngine !== "function") throw error;
          } finally {
            URL.revokeObjectURL(workerUrl);
          }
        }
        return webllm.CreateMLCEngine(model, { initProgressCallback });
      },
      async removeModel(model) {
        const webllm = await load();
        if (typeof webllm.deleteModelAllInfoInCache === "function") await webllm.deleteModelAllInfoInCache(model);
      }
    };
  }

  // src/webllm_host.ts
  var moduleUrl;
  var webLlm = new WebLlm(createBrowserBackend(() => moduleUrl));
  var EVENTS = ["status", "progress", "token", "done", "error"];
  function subscribe(spec) {
    const context = currentContext();
    if (!context) throw new Error("webllm.subscribe requires a running app");
    if (!spec || typeof spec !== "object" || Array.isArray(spec)) throw new Error("webllm.subscribe expects an object of action names");
    const names = spec;
    for (const key2 of Object.keys(names)) {
      if (!EVENTS.includes(key2)) throw new Error(`Unknown webllm event: ${key2}`);
      if (typeof names[key2] !== "string") throw new Error(`webllm.subscribe ${key2} must be an action name`);
    }
    const owner = context.logicOwner ?? "";
    const root = rootContext ?? context;
    const handlers = {};
    for (const key2 of EVENTS) {
      const action = names[key2];
      if (!action) continue;
      const qualified = owner ? `${owner}.${action}` : action;
      handlers[key2] = (args) => {
        withContext(root, () => {
          root.app.invokeAction(qualified, args);
          root.app.render();
        });
      };
    }
    webLlm.subscribe(owner, handlers);
  }
  var rootContext = null;
  function runWebLlmAction(name2, args) {
    switch (name2) {
      case "subscribe":
        subscribe(args[0]);
        return true;
      case "select":
        void webLlm.select(String(args[0] ?? ""));
        return true;
      case "install":
        void webLlm.install(args[0] != null ? String(args[0]) : void 0);
        return true;
      case "generate": {
        const options = args[1] ?? {};
        void webLlm.generate(String(args[0] ?? ""), typeof options === "object" ? options : {}, currentContext()?.logicOwner ?? "");
        return true;
      }
      case "cancel":
        webLlm.cancel();
        return true;
      case "remove":
        void webLlm.remove(args[0] != null ? String(args[0]) : void 0);
        return true;
      default:
        throw new Error(`Unknown webllm action: ${name2}`);
    }
  }

  // src/midi.ts
  function listInputs(access) {
    if (!access) return [];
    const raw = access.inputs;
    const iter = typeof raw?.values === "function" ? raw.values() : raw;
    return Array.from(iter);
  }
  function toDeviceInfo(input) {
    return {
      id: String(input.id ?? ""),
      name: String(input.name || "MIDI Input"),
      manufacturer: String(input.manufacturer || ""),
      state: String(input.state || "connected")
    };
  }
  var MidiController = class {
    constructor(backend) {
      this.backend = backend;
      this.config = {};
      this.access = null;
      this.attached = /* @__PURE__ */ new Map();
      this.selected = "all";
      this.state = "disconnected";
      this.subscribers = /* @__PURE__ */ new Map();
    }
    get status() {
      return this.state;
    }
    get selectedDevice() {
      return this.selected;
    }
    get devices() {
      return listInputs(this.access).map(toDeviceInfo);
    }
    subscribe(key2, handlers) {
      this.subscribers.set(key2, handlers);
      handlers.status?.([this.state, this.selected, this.devices]);
      return () => {
        if (this.subscribers.get(key2) === handlers) this.subscribers.delete(key2);
      };
    }
    configure(config) {
      this.detachInputs();
      if (this.access) this.access.onstatechange = null;
      this.access = null;
      this.config = config ?? {};
      this.selected = "all";
      this.setStatus(this.backend.isSupported() ? "disconnected" : "unsupported");
    }
    emit(name2, args) {
      for (const handlers of [...this.subscribers.values()]) handlers[name2]?.(args);
    }
    setStatus(status) {
      this.state = status;
      this.emit("status", [status, this.selected, this.devices]);
    }
    detachInputs() {
      for (const input of this.attached.values()) input.onmidimessage = null;
      this.attached.clear();
    }
    rebindInputs() {
      this.detachInputs();
      const inputs = listInputs(this.access);
      if (this.selected !== "all" && !inputs.some((input) => input.id === this.selected)) {
        this.selected = "all";
      }
      for (const input of inputs) {
        if (this.selected !== "all" && input.id !== this.selected) continue;
        const deviceName = String(input.name || "MIDI Input");
        input.onmidimessage = (event) => this.handleMessage(event?.data, deviceName);
        this.attached.set(input.id, input);
      }
      this.emit("devices", [this.devices]);
    }
    channelAllowed(channel) {
      const filter2 = this.config.channel;
      return filter2 == null || filter2 === "all" || Number(filter2) === channel;
    }
    handleMessage(data, deviceName) {
      if (!data || data.length < 2) return;
      const status = data[0] & 240;
      const channel = (data[0] & 15) + 1;
      if (!this.channelAllowed(channel)) return;
      const d1 = data[1] & 127;
      const d2 = data.length > 2 ? data[2] & 127 : 0;
      if (status === 144) {
        if (d2 > 0) this.emit("note_on", [d1, Number((d2 / 127).toFixed(4)), channel, deviceName]);
        else this.emit("note_off", [d1, channel, deviceName]);
      } else if (status === 128) {
        this.emit("note_off", [d1, channel, deviceName]);
      } else if (status === 176) {
        this.emit("cc", [d1, d2, channel, deviceName]);
      } else if (status === 224) {
        const value = (d2 << 7 | d1) - 8192;
        this.emit("pitch_bend", [Number((value / 8192).toFixed(4)), channel, deviceName]);
      }
    }
    async connect() {
      if (typeof window !== "undefined" && window.isSecureContext === false) {
        this.setStatus("error");
        this.emit("error", ["Web MIDI requires https:// or http://localhost (current page is not a secure context)."]);
        return;
      }
      if (!this.backend.isSupported()) {
        this.setStatus("unsupported");
        this.emit("error", ["Web MIDI is not available in this browser. Try Chrome, Edge, or Firefox."]);
        return;
      }
      if (this.access) {
        this.rebindInputs();
        this.setStatus("connected");
        return;
      }
      this.setStatus("connecting");
      try {
        const access = await this.backend.requestAccess(this.config.sysex === true);
        this.access = access;
        access.onstatechange = () => {
          this.rebindInputs();
          this.setStatus("connected");
        };
        this.rebindInputs();
        this.setStatus("connected");
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        this.setStatus("error");
        this.emit("error", [message]);
      }
    }
    select(deviceId) {
      const next2 = String(deviceId || "all").trim() || "all";
      this.selected = next2;
      if (this.access) this.rebindInputs();
      this.setStatus(this.state);
    }
    disconnect() {
      this.detachInputs();
      if (this.access) this.access.onstatechange = null;
      this.access = null;
      this.selected = "all";
      this.setStatus(this.backend.isSupported() ? "disconnected" : "unsupported");
    }
  };
  function createBrowserMidiBackend() {
    return {
      isSupported: () => typeof navigator !== "undefined" && typeof navigator.requestMIDIAccess === "function",
      requestAccess(sysex) {
        return navigator.requestMIDIAccess({ sysex });
      }
    };
  }

  // src/midi_host.ts
  var midiController = new MidiController(createBrowserMidiBackend());
  var EVENTS2 = ["status", "devices", "note_on", "note_off", "cc", "pitch_bend", "error"];
  var rootContext2 = null;
  function subscribe2(spec) {
    const context = currentContext();
    if (!context) throw new Error("midi.subscribe requires a running app");
    if (!spec || typeof spec !== "object" || Array.isArray(spec)) throw new Error("midi.subscribe expects an object of action names");
    const names = spec;
    for (const key2 of Object.keys(names)) {
      if (!EVENTS2.includes(key2)) throw new Error(`Unknown midi event: ${key2}`);
      if (typeof names[key2] !== "string") throw new Error(`midi.subscribe ${key2} must be an action name`);
    }
    const owner = context.logicOwner ?? "";
    const root = rootContext2 ?? context;
    const handlers = {};
    for (const key2 of EVENTS2) {
      const action = names[key2];
      if (!action) continue;
      const qualified = owner ? `${owner}.${action}` : action;
      handlers[key2] = (args) => {
        withContext(root, () => {
          root.app.invokeAction(qualified, args);
          root.app.render();
        });
      };
    }
    midiController.subscribe(owner, handlers);
  }
  function runMidiAction(name2, args) {
    switch (name2) {
      case "subscribe":
        subscribe2(args[0]);
        return true;
      case "connect":
        void midiController.connect();
        return true;
      case "select":
        midiController.select(String(args[0] ?? "all"));
        return true;
      case "disconnect":
        midiController.disconnect();
        return true;
      default:
        throw new Error(`Unknown midi action: ${name2}`);
    }
  }

  // src/builtins/command.ts
  var STOP = "stop";
  var NO_ACTION = "do_not_action";

  // src/builtins/log.ts
  function handleLog(statement, locals) {
    if (!statement.startsWith("log ")) return void 0;
    const msg = interpolate(statement.slice(4), buildScope(locals));
    console.log(msg);
    return msg;
  }
  var logCommand = {
    prefix: ["log"],
    signature: "log <expression>",
    description: "Logs the interpolated expression to the console",
    handler: handleLog
  };

  // src/builtins/delete.ts
  function handleDelete(statement, locals) {
    if (!statement.startsWith("delete ")) return void 0;
    const path = statement.slice(7).trim();
    deletePath(path, locals);
    return true;
  }
  var deleteCommand = {
    prefix: ["delete", "del", "rm", "remove", "rmv", "destroy"],
    signature: "delete <path>",
    description: "Deletes a value at the given path from locals",
    handler: handleDelete
  };

  // src/builtins/invert.ts
  function handleInvert(statement, locals) {
    if (!statement.startsWith("invert ")) return void 0;
    const path = statement.slice(7).trim();
    const current = Boolean(evaluateExpression2(path, buildScope(locals)));
    assignPath2(path, !current, locals);
    return !current;
  }
  var invertCommand = {
    prefix: ["invert"],
    signature: "invert <path>",
    description: "Inverts a boolean value at the given path",
    handler: handleInvert
  };

  // src/builtins/increment.ts
  function handleIncrement(statement, locals) {
    if (statement.startsWith("increment") || statement.startsWith("inc")) {
      const trimmed = statement.replace("increment ", "").replace("inc ", "");
      const tokens2 = trimmed.split(" ");
      if (tokens2.length != 3) return void 0;
      if (tokens2[1] != "by") return void 0;
      const path2 = tokens2[0];
      const valueExpression = tokens2[2];
      const value = evaluateExpression2(valueExpression, buildScope(locals));
      return incrementBy(path2, Number(value), locals);
    }
    if (!statement.endsWith("++")) return void 0;
    const path = statement.slice(0, -2).trim();
    return incrementBy(path, 1, locals);
  }
  function incrementBy(path, value, locals) {
    let evaled = evaluateExpression2(path, buildScope(locals));
    if (evaled === path) evaled = 0;
    let current = Number(evaled);
    if (isNaN(current)) current = 0;
    const newValue = current + value;
    assignPath2(path, newValue, locals);
    return newValue;
  }
  var incrementCommand = {
    prefix: ["increment", "inc"],
    postfix: ["++"],
    signature: "<path>++ | increment <path> by <number> | inc <path> by <number>",
    description: "Increments a numeric value at the given path",
    handler: handleIncrement
  };

  // src/builtins/decrement.ts
  function handleDecrement(statement, locals) {
    if (statement.startsWith("decrement") || statement.startsWith("dec")) {
      const trimmed = statement.replace("decrement ", "").replace("dec ", "");
      const tokens2 = trimmed.split(" ");
      if (tokens2.length != 3) return void 0;
      if (tokens2[1] != "by") return void 0;
      const path2 = tokens2[0];
      const valueExpression = tokens2[2];
      const value = evaluateExpression2(valueExpression, buildScope(locals));
      return decrementBy(path2, Number(value), locals);
    }
    if (!statement.endsWith("--")) return void 0;
    const path = statement.slice(0, -2).trim();
    return decrementBy(path, 1, locals);
  }
  function decrementBy(path, value, locals) {
    let evaled = evaluateExpression2(path, buildScope(locals));
    if (evaled === path) evaled = 0;
    let current = Number(evaled);
    if (isNaN(current)) current = 0;
    const newValue = current - value;
    assignPath2(path, newValue, locals);
    return newValue;
  }
  var decrementCommand = {
    postfix: ["--"],
    prefix: ["decrement", "dec"],
    signature: "<path>-- or decrement <path> by <value> or dec <path> by <value>",
    description: "Decrements a numeric value at the given path",
    handler: handleDecrement
  };

  // src/builtins/swap.ts
  function handleSwap(statement, locals) {
    if (!statement.startsWith("swap ")) return void 0;
    const tokens2 = statement.split(/\s+/);
    if (tokens2.length < 3) return void 0;
    const targetPath = tokens2[1];
    if (tokens2.length === 3) {
      const val = evaluateExpression2(tokens2[2], buildScope(locals));
      assignPath2(targetPath, val, locals);
      return true;
    }
    const aExpr = tokens2[2];
    const bExpr = tokens2[3];
    const aValue = evaluateExpression2(aExpr, buildScope(locals));
    const bValue = evaluateExpression2(bExpr, buildScope(locals));
    const current = evaluateExpression2(targetPath, buildScope(locals));
    if (current === aValue) {
      assignPath2(targetPath, bValue, locals);
    } else {
      assignPath2(targetPath, aValue, locals);
    }
    return true;
  }
  var swapCommand = {
    prefix: ["swap"],
    signature: "swap <path> <A> <B>",
    description: "Swaps the values of A and B at path",
    handler: handleSwap
  };

  // src/builtins/stop.ts
  function handleStop(statement, locals) {
    if (statement.trim() !== STOP) return void 0;
    return STOP;
  }
  var stopCommand = {
    prefix: [STOP],
    signature: STOP,
    description: "Stops execution of the current script",
    handler: handleStop
  };

  // src/builtins/push.ts
  function handlePush(statement, locals) {
    if (!statement.startsWith("push ")) return void 0;
    const tokens2 = statement.split(/\s+/);
    if (tokens2.length < 3) return void 0;
    const targetPath = tokens2[1];
    const valueExpr = tokens2.slice(2).join(" ");
    const collection = evaluateExpression2(targetPath, buildScope(locals));
    if (!Array.isArray(collection)) return void 0;
    const value = evaluateExpression2(valueExpr, buildScope(locals));
    collection.push(value);
    assignPath2(targetPath, collection, locals);
    return true;
  }
  var pushCommand = {
    prefix: ["push"],
    signature: "push <path> <valueExpression>",
    description: "Pushes a value onto the array at the given path",
    handler: handlePush
  };

  // src/builtins/max.ts
  function handleMax(statement, locals) {
    if (!statement.startsWith("max ")) return void 0;
    const rest = statement.slice(4).trim();
    const [pathPart, varPart] = rest.split(/\s+as\s+/);
    if (!pathPart) return void 0;
    const arr = evaluateExpression2(pathPart, buildScope(locals));
    if (!Array.isArray(arr) || arr.length === 0) return void 0;
    const maxVal = Math.max(...arr.map((v) => Number(v)));
    if (varPart) {
      assignPath2(varPart, maxVal, locals);
    }
    return maxVal;
  }
  var maxCommand = {
    prefix: ["max"],
    signature: "max <arrayPath> as <var>",
    description: "Finds maximum numeric value in an array",
    handler: handleMax
  };

  // src/builtins/min.ts
  function handleMin(statement, locals) {
    if (!statement.startsWith("min ")) return void 0;
    const rest = statement.slice(4).trim();
    const [pathPart, varPart] = rest.split(/\s+as\s+/);
    if (!pathPart) return void 0;
    const arr = evaluateExpression2(pathPart, buildScope(locals));
    if (!Array.isArray(arr) || arr.length === 0) return void 0;
    const minVal = Math.min(...arr.map((v) => Number(v)));
    if (varPart) {
      assignPath2(varPart, minVal, locals);
    }
    return minVal;
  }
  var minCommand = {
    prefix: ["min"],
    signature: "min <arrayPath> as <var>",
    description: "Finds minimum numeric value in an array",
    handler: handleMin
  };

  // src/builtins/delay.ts
  function handleDelay(statement, locals) {
    if (!statement.startsWith("delay ")) return void 0;
    const rest = statement.slice(6).trim();
    const msMatch = rest.match(/^([0-9]*\.?[0-9]+)\s*(ms|s)?$/i);
    if (!msMatch) return void 0;
    let ms = Number(msMatch[1]);
    const unit = msMatch[2] ? msMatch[2].toLowerCase() : "ms";
    if (unit === "s") ms *= 1e3;
    const start = Date.now();
    while (Date.now() - start < ms) {
    }
    return true;
  }
  var delayCommand = {
    prefix: ["delay"],
    signature: "delay <duration>ms",
    description: "Pauses execution for a given number of milliseconds",
    handler: handleDelay
  };

  // src/builtins/unique.ts
  function handleUnique(statement, locals) {
    if (!statement.startsWith("unique ")) return void 0;
    const rest = statement.slice(7).trim();
    const [pathPart, varPart] = rest.split(/\s+as\s+/);
    if (!pathPart) return void 0;
    const arr = evaluateExpression2(pathPart, buildScope(locals));
    if (!Array.isArray(arr)) return void 0;
    const uniq = Array.from(new Set(arr));
    if (varPart) {
      assignPath2(varPart, uniq, locals);
    }
    return uniq;
  }
  var uniqueCommand = {
    prefix: ["unique"],
    signature: "unique <arrayPath> as <var>",
    description: "Removes duplicate entries from an array",
    handler: handleUnique
  };

  // src/builtins/sum.ts
  function handleSum(statement, locals) {
    if (!statement.startsWith("sum ")) return void 0;
    const rest = statement.slice(4).trim();
    const [pathPart, varPart] = rest.split(/\s+as\s+/);
    if (!pathPart) return void 0;
    const arr = evaluateExpression2(pathPart, buildScope(locals));
    if (!Array.isArray(arr)) return void 0;
    const total = arr.reduce((acc, cur) => acc + Number(cur), 0);
    if (varPart) {
      assignPath2(varPart, total, locals);
    }
    return total;
  }
  var sumCommand = {
    prefix: ["sum"],
    signature: "sum <arrayPath> as <var>",
    description: "Sums numeric values in an array and stores the result",
    handler: handleSum
  };

  // src/builtins/randomize.ts
  function handleRandomize(statement, locals) {
    if (!statement.startsWith("randomize ")) return void 0;
    const rest = statement.slice(9).trim();
    const parts = rest.split(/\s+/);
    if (parts.length >= 2 && !isNaN(Number(parts[0])) && !isNaN(Number(parts[1]))) {
      const min = Number(parts[0]);
      const max = Number(parts[1]);
      let varName;
      if (parts.length > 3 && parts[2] === "as") {
        varName = parts[3];
      }
      const rand = Math.floor(Math.random() * (max - min + 1)) + min;
      if (varName) {
        assignPath2(varName, rand, locals);
      }
      return rand;
    }
    const asIndex = parts.indexOf("as");
    if (parts.length >= 1) {
      const pathExpr = parts.slice(0, asIndex).join(" ");
      const varName = parts[asIndex + 1];
      const arr = evaluateExpression2(pathExpr, buildScope(locals));
      if (!Array.isArray(arr)) return void 0;
      const shuffled2 = arr.slice();
      for (let i = shuffled2.length - 1; i > 0; i--) {
        const j = Math.floor(Math.random() * (i + 1));
        [shuffled2[i], shuffled2[j]] = [shuffled2[j], shuffled2[i]];
      }
      if (varName) {
        assignPath2(varName, shuffled2, locals);
      }
      return shuffled2;
    }
    return void 0;
  }
  var randomizeCommand = {
    prefix: ["randomize"],
    signature: "randomize <min> <max> as <var> | randomize <arrayPath> as <var>",
    description: "Generates a random number in a range or shuffles an array",
    handler: handleRandomize
  };

  // src/builtins/count.ts
  function handleCount(statement, locals) {
    if (!statement.startsWith("count ")) return void 0;
    const rest = statement.slice(6).trim();
    const [pathPart, varPart] = rest.split(/\s+as\s+/);
    if (!pathPart) return void 0;
    const value = evaluateExpression2(pathPart, buildScope(locals));
    let count;
    if (Array.isArray(value)) {
      count = value.length;
    } else if (value && typeof value === "object") {
      count = Object.keys(value).length;
    } else {
      count = 0;
    }
    if (varPart) {
      assignPath2(varPart, count, locals);
    }
    return count;
  }
  var countCommand = {
    prefix: ["count"],
    signature: "count <path> as <var>",
    description: "Stores the length of an array or object keys count into a variable",
    handler: handleCount
  };

  // src/builtins/flatten.ts
  function handleFlatten(statement, locals) {
    if (!statement.startsWith("flatten ")) return void 0;
    const rest = statement.slice(8).trim();
    const [pathPart, varPart] = rest.split(/\s+as\s+/);
    if (!pathPart) return void 0;
    const value = evaluateExpression2(pathPart, buildScope(locals));
    if (!Array.isArray(value)) return void 0;
    const flatten = (arr) => {
      const out = [];
      for (const item of arr) {
        if (Array.isArray(item)) {
          out.push(...flatten(item));
        } else {
          out.push(item);
        }
      }
      return out;
    };
    const flat = flatten(value);
    if (varPart) {
      assignPath2(varPart, flat, locals);
    }
    return flat;
  }
  var flattenCommand = {
    prefix: ["flatten"],
    signature: "flatten <arrayPath> as <var>",
    description: "Flattens a nested array into a one\u2011dimensional array",
    handler: handleFlatten
  };

  // src/builtins/avg.ts
  function handleAvg(statement, locals) {
    if (!statement.startsWith("avg ")) return void 0;
    const rest = statement.slice(4).trim();
    const [pathPart, varPart] = rest.split(/\s+as\s+/);
    if (!pathPart) return void 0;
    const arr = evaluateExpression2(pathPart, buildScope(locals));
    if (!Array.isArray(arr) || arr.length === 0) return void 0;
    const total = arr.reduce((acc, cur) => acc + Number(cur), 0);
    const avg = total / arr.length;
    if (varPart) {
      assignPath2(varPart, avg, locals);
    }
    return avg;
  }
  var avgCommand = {
    prefix: ["avg"],
    signature: "avg <arrayPath> as <var>",
    description: "Computes average of numeric array values",
    handler: handleAvg
  };

  // src/builtins/clone.ts
  function handleClone(statement, locals) {
    if (!statement.startsWith("clone ")) return void 0;
    const rest = statement.slice(6).trim();
    const match = rest.match(/^(.*?)\s+to\s+(.*)$/);
    let src;
    let dest = null;
    if (!match) {
      src = rest;
    } else {
      src = match[1].trim();
      dest = match[2].trim();
    }
    if (!src) return void 0;
    const value = evaluateExpression2(src, buildScope(locals));
    const copy = JSON.parse(JSON.stringify(value));
    if (dest) {
      assignPath2(dest, copy, locals);
    }
    return copy;
  }
  var cloneCommand = {
    prefix: ["clone"],
    signature: "clone <srcPath> to <destPath>",
    description: "Deep\u2011copies a value from source to destination",
    handler: handleClone
  };

  // src/builtins/parse_json.ts
  function handleParseJson(statement, locals) {
    const match = statement.trim().match(/^parse-json\s+(.+)$/);
    if (!match) return void 0;
    const source = evaluateExpression2(match[1], buildScope(locals, statement));
    if (typeof source !== "string") throw new Error("parse-json: expected a string");
    try {
      return JSON.parse(source);
    } catch {
      throw new Error("parse-json: invalid JSON");
    }
  }
  var parseJsonCommand = {
    prefix: ["parse-json"],
    signature: "x = parse-json <expr>",
    description: "Parses a JSON string and returns the value",
    handler: handleParseJson
  };

  // src/builtins/fetch.ts
  var allowedMethods = /* @__PURE__ */ new Set(["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"]);
  var DEFAULT_FETCH_LIMITS = { timeoutMs: 1e4, maxBodyBytes: 1024 * 1024 };
  var forbiddenHeaders = /* @__PURE__ */ new Set([
    "accept-charset",
    "accept-encoding",
    "access-control-request-headers",
    "access-control-request-method",
    "connection",
    "content-length",
    "cookie",
    "cookie2",
    "date",
    "dnt",
    "expect",
    "host",
    "keep-alive",
    "origin",
    "permissions-policy",
    "referer",
    "set-cookie",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "user-agent",
    "via",
    "x-http-method",
    "x-http-method-override",
    "x-method-override"
  ]);
  function isObject(value) {
    return value !== null && typeof value === "object" && !Array.isArray(value);
  }
  function parseRequestOptions(value) {
    if (!isObject(value)) throw new FetchError("fetch: options must be an object");
    const options = { ...DEFAULT_FETCH_LIMITS };
    const boundedInteger = (item, field2, max) => {
      if (typeof item === "number" && Number.isInteger(item) && item >= 1 && item <= max) return item;
      throw new FetchError(`fetch: ${field2} must be an integer from 1 to ${max}`);
    };
    let autoJsonContentType = false;
    for (const [field2, item] of Object.entries(value)) {
      switch (field2) {
        case "method": {
          if (typeof item !== "string") throw new FetchError("fetch: method must be a string");
          const upper = item.trim().toUpperCase();
          if (!allowedMethods.has(upper)) {
            throw new FetchError(`fetch: unsupported HTTP method '${item}'`);
          }
          options.method = upper;
          break;
        }
        case "body": {
          if (typeof item === "string") {
            options.body = item;
          } else if (item !== null && typeof item === "object") {
            options.body = JSON.stringify(item);
            autoJsonContentType = true;
          } else {
            throw new FetchError("fetch: body must be a string or JSON object/array");
          }
          break;
        }
        case "timeout_ms":
          options.timeoutMs = boundedInteger(item, field2, 6e4);
          break;
        case "max_body_bytes":
          options.maxBodyBytes = boundedInteger(item, field2, 8 * 1024 * 1024);
          break;
        case "redirect":
          if (item !== "follow" && item !== "error") throw new FetchError("fetch: redirect must be follow or error");
          options.redirect = item;
          break;
        case "headers": {
          if (!isObject(item)) throw new FetchError("fetch: headers must be an object");
          const headers = new Headers();
          for (const [header3, value2] of Object.entries(item)) {
            const name2 = header3.toLowerCase();
            if (!/^[!#$%&'*+.^_`|~0-9a-z-]+$/.test(name2)) throw new FetchError("fetch: invalid header name");
            if (forbiddenHeaders.has(name2) || name2.startsWith("proxy-") || name2.startsWith("sec-")) {
              throw new FetchError(`fetch: request header ${name2} is not supported`);
            }
            if (typeof value2 !== "string") throw new FetchError("fetch: header values must be strings");
            if (/[^\t\x20-\x7e]/.test(value2)) throw new FetchError("fetch: invalid header value");
            if (headers.has(name2)) throw new FetchError("fetch: duplicate header name");
            headers.set(name2, value2);
          }
          if (Object.keys(item).length > 0) options.headers = headers;
          break;
        }
        default:
          throw new FetchError(`fetch: unknown option ${field2}`);
      }
    }
    const method = options.method ?? "GET";
    if (options.body !== void 0 && (method === "GET" || method === "HEAD")) {
      throw new FetchError(`fetch: ${method} requests cannot include a body`);
    }
    if (autoJsonContentType) {
      if (!options.headers) options.headers = new Headers();
      if (!options.headers.has("content-type")) {
        options.headers.set("content-type", "application/json");
      }
    }
    if (options.headers) {
      if (options.redirect === "follow") throw new FetchError("fetch: requests with custom headers cannot follow redirects");
      options.redirect = "error";
    }
    return options;
  }
  var FetchError = class extends Error {
    constructor(message, status = 0) {
      super(message);
      this.status = status;
    }
  };
  function redactUrl(url) {
    const safe = new URL(url.href);
    safe.username = "";
    safe.password = "";
    safe.search = "";
    safe.hash = "";
    return safe.href;
  }
  function parseUrl(value) {
    if (typeof value !== "string" || !value) throw new FetchError("fetch: URL must be a non-empty string");
    const base = typeof location !== "undefined" ? location.href : void 0;
    let url;
    try {
      url = new URL(value, base);
    } catch {
      throw new FetchError("fetch: not a valid URL");
    }
    if (url.protocol !== "http:" && url.protocol !== "https:") {
      throw new FetchError(`fetch: unsupported URL scheme '${url.protocol.slice(0, -1)}' (only http and https)`);
    }
    return url;
  }
  async function runFetch(target, limits = DEFAULT_FETCH_LIMITS) {
    const url = parseUrl(target);
    const shown = redactUrl(url);
    const tooLarge = () => new FetchError(`fetch: ${shown} response exceeded ${limits.maxBodyBytes} bytes`);
    const controller = new AbortController();
    let timedOut = false;
    const timer = setTimeout(() => {
      timedOut = true;
      controller.abort();
    }, limits.timeoutMs);
    try {
      const response = await fetch(url.href, {
        method: limits.method ?? "GET",
        body: limits.body,
        redirect: limits.redirect ?? "follow",
        headers: limits.headers,
        credentials: "omit",
        referrerPolicy: "no-referrer",
        signal: controller.signal
      });
      const declared = Number(response.headers.get("content-length"));
      if (declared > limits.maxBodyBytes) throw tooLarge();
      const chunks = [];
      let total = 0;
      const reader = response.body?.getReader();
      if (reader) {
        for (; ; ) {
          const { done, value } = await reader.read();
          if (done) break;
          total += value.byteLength;
          if (total > limits.maxBodyBytes) {
            await reader.cancel();
            throw tooLarge();
          }
          chunks.push(value);
        }
      }
      const bytes = new Uint8Array(total);
      let offset = 0;
      for (const chunk of chunks) {
        bytes.set(chunk, offset);
        offset += chunk.byteLength;
      }
      return {
        status: response.status,
        ok: response.ok,
        url: response.url ? redactUrl(new URL(response.url)) : shown,
        content_type: response.headers.get("content-type") ?? "",
        body: new TextDecoder().decode(bytes)
      };
    } catch (error) {
      if (error instanceof FetchError) throw error;
      if (timedOut) throw new FetchError(`fetch: ${shown} timed out after ${limits.timeoutMs / 1e3}s`);
      const reason = limits.redirect === "error" ? "network error, redirect, or blocked by CORS" : "network error or blocked by CORS";
      throw new FetchError(`fetch: request to ${shown} failed (${reason})`);
    } finally {
      clearTimeout(timer);
    }
  }
  async function runFetchJson(target, limits) {
    const result = await runFetch(target, limits);
    const shown = redactUrl(new URL(result.url));
    if (!result.ok) throw new FetchError(`fetch-json: ${shown} returned HTTP ${result.status}`, result.status);
    try {
      return JSON.parse(result.body);
    } catch {
      throw new FetchError(`fetch-json: ${shown} did not return valid JSON`, result.status);
    }
  }
  function parseFetchAssignment(statement) {
    const match = statement.trim().match(/^([A-Za-z_][\w.[\]'"]*)\s*=\s*(fetch|fetch-json)\s+(.+?)(?:\s+catch\s+(\S+))?$/);
    if (!match) return null;
    return { target: match[1], kind: match[2], urlExpr: match[3], onError: match[4] };
  }
  function runFetchAssignment(pending, locals) {
    const context = ctx();
    return Promise.resolve().then(() => withContext(context, () => runRequest(pending.kind, pending.urlExpr, locals)));
  }
  function runRequest(kind, request2, locals) {
    const options = request2.match(/\s+options\s+([A-Za-z_$][\w$]*(?:\.[A-Za-z_$][\w$]*)*)$/);
    const url = options ? request2.slice(0, options.index) : request2;
    const scope = buildScope(locals, request2);
    const config = options ? parseRequestOptions(evaluateExpression2(options[1], scope)) : void 0;
    return (kind === "fetch" ? runFetch : runFetchJson)(evaluateExpression2(url, scope), config);
  }
  function reportFetchFailure(error, onError, locals) {
    const message = error instanceof Error ? error.message : String(error);
    if (onError) {
      if (locals && Object.keys(locals).length) {
        ctx().app.invokeAction(onError, [{ status: error instanceof FetchError ? error.status : 0, message }], locals);
        ctx().app.render();
      } else deliver(onError, { status: error instanceof FetchError ? error.status : 0, message });
    } else console.warn(message);
  }
  function deliver(action, payload) {
    const app = ctx().app;
    app.invokeAction(action, [payload]);
    app.render();
  }
  function makeHandler(name2) {
    return (statement, locals) => {
      const match = statement.trim().match(new RegExp(`^${name2}\\s+(.+?)\\s+then\\s+(\\S+)(?:\\s+catch\\s+(\\S+))?$`));
      if (!match) return void 0;
      const [, urlExpr, onSuccess, onError] = match;
      const context = ctx();
      Promise.resolve().then(() => withContext(context, () => runRequest(name2, urlExpr, locals))).then(
        (value) => withContext(context, () => deliver(onSuccess, value)),
        (error) => withContext(context, () => reportFetchFailure(error, onError))
      );
      return true;
    };
  }
  var fetchCommand = {
    prefix: ["fetch"],
    signature: "fetch <url> [options <binding>] then <action> [catch <action>]",
    description: "HTTP request (defaults to GET; supports method and body via options); calls the action with { status, ok, url, content_type, body }",
    handler: makeHandler("fetch")
  };
  var fetchJsonCommand = {
    prefix: ["fetch-json"],
    signature: "fetch-json <url> [options <binding>] then <action> [catch <action>]",
    description: "HTTP request returning parsed JSON (defaults to GET; supports method and body via options), or calls the catch action on failure",
    handler: makeHandler("fetch-json")
  };

  // src/builtins/timer.ts
  function handleStartTimer(statement, _locals) {
    if (!statement.startsWith("start-timer ") && !statement.startsWith("interval ")) return void 0;
    const rest = statement.startsWith("start-timer ") ? statement.slice(12).trim() : statement.slice(9).trim();
    const match = rest.match(/^([A-Za-z_][\w-]*)\s*([0-9]*\.?[0-9]+)\s*(ms|s)?$/i);
    if (!match) return void 0;
    const action = match[1];
    let ms = Number(match[2]);
    if (match[3]?.toLowerCase() === "s") ms *= 1e3;
    const app = ctx().app;
    if (app.startTimer) {
      app.startTimer(action, ms);
    }
    return true;
  }
  function handleStopTimer(statement, _locals) {
    const trimmed = statement.trim();
    if (trimmed !== "stop-timer" && trimmed !== "clear-timer" && trimmed !== "clear-interval") return void 0;
    const app = ctx().app;
    if (app.stopTimer) {
      app.stopTimer();
    }
    return true;
  }
  var startTimerCommand = {
    prefix: ["start-timer", "interval"],
    signature: "start-timer <action> <duration>ms",
    description: "Starts a periodic timer calling the named action",
    handler: handleStartTimer
  };
  var stopTimerCommand = {
    prefix: ["stop-timer", "clear-timer", "clear-interval"],
    signature: "stop-timer",
    description: "Stops the active periodic timer",
    handler: handleStopTimer
  };

  // src/builtins/location.ts
  function failure(error) {
    switch (error.code) {
      case 1:
        return { code: "denied", message: "Location permission was denied." };
      case 2:
        return { code: "unavailable", message: "Location is unavailable." };
      case 3:
        return { code: "timeout", message: "Location request timed out." };
      default:
        return { code: "unavailable", message: "Location is unavailable." };
    }
  }
  function deliver2(action, value, locals) {
    const app = ctx().app;
    if (Object.keys(locals).length) app.invokeAction(action, [value], locals);
    else app.invokeAction(action, [value]);
    app.render();
  }
  function report(action, error, locals) {
    if (action) deliver2(action, error, locals);
    else console.warn(`location: ${error.message}`);
  }
  function requestLocation(onSuccess, onError, locals) {
    const context = ctx();
    if (typeof navigator === "undefined" || !navigator.geolocation) {
      report(onError, { code: "unavailable", message: "Location is unavailable in this browser." }, locals);
      return;
    }
    navigator.geolocation.getCurrentPosition(
      (position) => withContext(context, () => deliver2(onSuccess, {
        latitude: position.coords.latitude,
        longitude: position.coords.longitude,
        accuracy: position.coords.accuracy,
        timestamp: position.timestamp
      }, locals)),
      (error) => withContext(context, () => report(onError, failure(error), locals)),
      { enableHighAccuracy: false, timeout: 1e4, maximumAge: 6e4 }
    );
  }
  function locationHandler(statement, actionLocals) {
    const locals = { ...actionLocals };
    const match = statement.trim().match(
      /^location\.(current|if-granted)\s+then\s+([A-Za-z_][\w.-]*)(?:\s+catch\s+([A-Za-z_][\w.-]*))?$/
    );
    if (!match) throw new Error("Use location.current then <action> [catch <action>] or location.if-granted then <action> [catch <action>]");
    const [, mode, success, onError] = match;
    if (mode === "current") {
      requestLocation(success, onError, locals);
    } else {
      const context = ctx();
      if (typeof navigator === "undefined" || !navigator.permissions) {
        report(onError, { code: "unavailable", message: "Location permission status is unavailable." }, locals);
        return true;
      }
      navigator.permissions.query({ name: "geolocation" }).then(
        (permission) => withContext(context, () => {
          if (permission.state === "granted") requestLocation(success, onError, locals);
          else report(onError, { code: permission.state, message: "Location permission has not been granted." }, locals);
        }),
        () => withContext(context, () => report(onError, {
          code: "unavailable",
          message: "Location permission status is unavailable."
        }, locals))
      );
    }
    return true;
  }
  var locationCommand = {
    prefix: ["location.current", "location.if-granted"],
    signature: "location.current then <action> [catch <action>]",
    description: "Request browser location or use it only if permission is already granted.",
    handler: locationHandler
  };

  // src/builtins/str_list.ts
  function splitAs(rest) {
    const match = rest.match(/^(.*?)\s+as\s+([A-Za-z_][\w.[\]]*)$/);
    if (match) return [match[1].trim(), match[2].trim()];
    return [rest.trim(), void 0];
  }
  function splitArgs(raw) {
    const args = [];
    let current = "";
    let inStr = false;
    let quote = "";
    let escaped = false;
    let depth = 0;
    for (let i = 0; i < raw.length; i++) {
      const ch = raw[i];
      if (inStr) {
        current += ch;
        if (escaped) escaped = false;
        else if (ch === "\\") escaped = true;
        else if (ch === quote) inStr = false;
      } else if (ch === '"' || ch === "'") {
        inStr = true;
        quote = ch;
        current += ch;
      } else if (ch === "(" || ch === "[" || ch === "{") {
        depth++;
        current += ch;
      } else if (ch === ")" || ch === "]" || ch === "}") {
        if (depth > 0) depth--;
        current += ch;
      } else if ((ch === " " || ch === "	") && depth === 0) {
        if (current) {
          args.push(current);
          current = "";
        }
      } else {
        current += ch;
      }
    }
    if (current) args.push(current);
    return args;
  }
  function toText(value) {
    if (value === null || value === void 0) return "";
    if (typeof value === "object") return JSON.stringify(value);
    return String(value);
  }
  function finish(result, target, locals) {
    if (target) assignPath2(target, result, locals);
    return result;
  }
  var strLowerCommand = {
    prefix: ["str.lower"],
    signature: "str.lower <expr> [as <var>]",
    description: "Convert a value to a lowercase string",
    handler(statement, locals) {
      if (!statement.startsWith("str.lower ")) return void 0;
      const [expr, target] = splitAs(statement.slice(10));
      if (!expr) return void 0;
      const result = toText(evaluateExpression2(expr, buildScope(locals))).toLowerCase();
      return finish(result, target, locals);
    }
  };
  var strTrimCommand = {
    prefix: ["str.trim"],
    signature: "str.trim <expr> [as <var>]",
    description: "Remove leading and trailing whitespace from a string",
    handler(statement, locals) {
      if (!statement.startsWith("str.trim ")) return void 0;
      const [expr, target] = splitAs(statement.slice(9));
      if (!expr) return void 0;
      const result = toText(evaluateExpression2(expr, buildScope(locals))).trim();
      return finish(result, target, locals);
    }
  };
  var strContainsCommand = {
    prefix: ["str.contains"],
    signature: "str.contains <haystack> <needle> [as <var>]",
    description: "Check whether a string contains a substring",
    handler(statement, locals) {
      if (!statement.startsWith("str.contains ")) return void 0;
      const [expr, target] = splitAs(statement.slice(13));
      const args = splitArgs(expr);
      if (args.length < 2) return void 0;
      const scope = buildScope(locals);
      const hay = toText(evaluateExpression2(args[0], scope));
      const needle = toText(evaluateExpression2(args.slice(1).join(" "), scope));
      return finish(hay.includes(needle), target, locals);
    }
  };
  var strSplitCommand = {
    prefix: ["str.split"],
    signature: "str.split <text> [separator] [as <var>]",
    description: "Split a string on whitespace or an explicit separator into an array",
    handler(statement, locals) {
      if (!statement.startsWith("str.split ")) return void 0;
      const [expr, target] = splitAs(statement.slice(10));
      const args = splitArgs(expr);
      if (!args.length) return void 0;
      const scope = buildScope(locals);
      const text = toText(evaluateExpression2(args[0], scope));
      const result = args.length >= 2 ? text.split(toText(evaluateExpression2(args.slice(1).join(" "), scope))) : text.trim() ? text.trim().split(/\s+/) : [];
      return finish(result, target, locals);
    }
  };
  var strJoinCommand = {
    prefix: ["str.join"],
    signature: "str.join <array> [separator] [as <var>]",
    description: "Join array elements into a single string with an optional separator",
    handler(statement, locals) {
      if (!statement.startsWith("str.join ")) return void 0;
      const [expr, target] = splitAs(statement.slice(9));
      const args = splitArgs(expr);
      if (!args.length) return void 0;
      const scope = buildScope(locals);
      const list = evaluateExpression2(args[0], scope);
      const sep = args.length >= 2 ? toText(evaluateExpression2(args.slice(1).join(" "), scope)) : "";
      const result = Array.isArray(list) ? list.map(toText).join(sep) : "";
      return finish(result, target, locals);
    }
  };
  var listSortByCommand = {
    prefix: ["list.sort-by"],
    signature: "list.sort-by <array> <field> [asc|desc] [as <var>]",
    description: "Return a new array sorted by a numeric or string object field",
    handler(statement, locals) {
      if (!statement.startsWith("list.sort-by ")) return void 0;
      const [expr, target] = splitAs(statement.slice(13));
      const args = splitArgs(expr);
      if (args.length < 2) return void 0;
      const scope = buildScope(locals);
      const list = evaluateExpression2(args[0], scope);
      const field2 = toText(evaluateExpression2(args[1], scope));
      const dir = args[2] ? toText(evaluateExpression2(args[2], scope)).toLowerCase() : "asc";
      const mult = dir === "desc" ? -1 : 1;
      const result = Array.isArray(list) ? [...list].sort((a, b) => {
        const av = a && typeof a === "object" ? a[field2] : a;
        const bv = b && typeof b === "object" ? b[field2] : b;
        if (typeof av === "number" && typeof bv === "number") return (av - bv) * mult;
        return toText(av).localeCompare(toText(bv)) * mult;
      }) : [];
      return finish(result, target, locals);
    }
  };
  var listSliceCommand = {
    prefix: ["list.slice"],
    signature: "list.slice <array> <start> [end] [as <var>]",
    description: "Return a shallow subarray slice from start to optional end index",
    handler(statement, locals) {
      if (!statement.startsWith("list.slice ")) return void 0;
      const [expr, target] = splitAs(statement.slice(11));
      const args = splitArgs(expr);
      if (args.length < 2) return void 0;
      const scope = buildScope(locals);
      const list = evaluateExpression2(args[0], scope);
      const start = Number(evaluateExpression2(args[1], scope)) || 0;
      const end = args[2] !== void 0 ? Number(evaluateExpression2(args[2], scope)) : void 0;
      const result = Array.isArray(list) ? list.slice(start, end) : [];
      return finish(result, target, locals);
    }
  };
  var listMapCommand = {
    prefix: ["list.map"],
    signature: "list.map <array> <field-path> [as <var>]",
    description: "Return an array of values selected by a dotted field path",
    handler(statement, locals) {
      const [expr, target] = splitAs(statement.slice("list.map".length));
      const args = splitArgs(expr);
      if (args.length !== 2) throw new Error("list.map requires an array and a dotted field path");
      const scope = buildScope(locals);
      return finish(listMap(evaluateExpression2(args[0], scope), evaluateExpression2(args[1], scope)), target, locals);
    }
  };
  var toJsonCommand = {
    prefix: ["to-json"],
    signature: "to-json <expr> [as <var>]",
    description: "Serialize a value to a JSON string",
    handler(statement, locals) {
      if (!statement.startsWith("to-json ")) return void 0;
      const [expr, target] = splitAs(statement.slice(8));
      if (!expr) return void 0;
      const value = evaluateExpression2(expr, buildScope(locals));
      return finish(JSON.stringify(value ?? null), target, locals);
    }
  };

  // src/builtins/index.ts
  var postfixMap = {};
  var prefixMap = {};
  var infixMap = {};
  function registerCommand(cmd) {
    for (const name2 of cmd.prefix || []) {
      prefixMap[name2] = cmd;
    }
    for (const name2 of cmd.postfix || []) {
      postfixMap[name2] = cmd;
    }
    for (const name2 of cmd.infix || []) {
      infixMap[name2] = cmd;
    }
  }
  registerCommand(logCommand);
  registerCommand(deleteCommand);
  registerCommand(invertCommand);
  registerCommand(incrementCommand);
  registerCommand(decrementCommand);
  registerCommand(swapCommand);
  registerCommand(stopCommand);
  registerCommand(pushCommand);
  registerCommand(maxCommand);
  registerCommand(minCommand);
  registerCommand(delayCommand);
  registerCommand(uniqueCommand);
  registerCommand(sumCommand);
  registerCommand(randomizeCommand);
  registerCommand(countCommand);
  registerCommand(flattenCommand);
  registerCommand(avgCommand);
  registerCommand(cloneCommand);
  registerCommand(startTimerCommand);
  registerCommand(stopTimerCommand);
  registerCommand(parseJsonCommand);
  registerCommand(fetchCommand);
  registerCommand(fetchJsonCommand);
  registerCommand(locationCommand);
  registerCommand(strLowerCommand);
  registerCommand(strTrimCommand);
  registerCommand(strContainsCommand);
  registerCommand(strSplitCommand);
  registerCommand(strJoinCommand);
  registerCommand(listSortByCommand);
  registerCommand(listSliceCommand);
  registerCommand(listMapCommand);
  registerCommand(toJsonCommand);
  function handleWhen(statement, locals) {
    const whenIndex = statement.lastIndexOf(" when ");
    if (whenIndex === -1) return statement;
    const conditionExpr = statement.slice(whenIndex + 6).trim();
    const commandPart = statement.slice(0, whenIndex).trim();
    const condResult = Boolean(evaluateExpression2(conditionExpr, buildScope(locals)));
    return condResult ? commandPart : null;
  }
  function handleBuiltin(statement, locals) {
    const cmd = getPrefixCmd(statement, locals) || getInfixCmd(statement, locals) || getPostfixCmd(statement, locals);
    if (!cmd) return void 0;
    const processed = handleWhen(statement, locals);
    if (processed === null) return NO_ACTION;
    const result = cmd.handler(processed, locals);
    return result !== void 0 ? result : false;
  }
  function getPrefixCmd(statement, locals) {
    const trimmed = statement.trim();
    const firstSpace = trimmed.indexOf(" ");
    const cmdName = firstSpace === -1 ? trimmed : trimmed.slice(0, firstSpace);
    return prefixMap[cmdName];
  }
  function getInfixCmd(statement, locals) {
    const whenIdx = statement.lastIndexOf(" when ");
    const everythingBeforeWhen = whenIdx !== -1 ? statement.slice(0, whenIdx) : statement;
    const parts = everythingBeforeWhen.split(" ");
    for (const part of parts) {
      if (infixMap[part]) {
        return infixMap[part];
      }
    }
    return void 0;
  }
  function getPostfixCmd(statement, locals) {
    const whenIdx = statement.lastIndexOf(" when ");
    const everythingBeforeWhen = whenIdx !== -1 ? statement.slice(0, whenIdx).trim() : statement.trim();
    for (const cmd of Object.values(postfixMap)) {
      if (cmd.postfix?.some((cmd2) => everythingBeforeWhen.endsWith(cmd2))) {
        return cmd;
      }
    }
    return void 0;
  }

  // src/pixel3d_session.ts
  var sessions = /* @__PURE__ */ new Map();
  function pixel3DSession(id, request2, notify2) {
    if (typeof document === "undefined") return;
    const previous = sessions.get(id);
    if (request2.command !== "start") {
      if (request2.command === "stop") previous?.stop();
      else previous?.port.postMessage(request2.command);
      return;
    }
    previous?.stop();
    const snapshot = JSON.parse(JSON.stringify(request2));
    const channel = new MessageChannel();
    const port = channel.port1;
    let frame = null;
    const timeout = window.setTimeout(() => fail("Game startup timed out"), 15e3);
    function stop() {
      clearTimeout(timeout);
      port.close();
      channel.port2.close();
      if (frame) {
        frame.onload = null;
        frame.removeAttribute("srcdoc");
        frame.removeAttribute("src");
      }
      sessions.delete(id);
    }
    function fail(message) {
      stop();
      notify2("error", message);
    }
    sessions.set(id, { port, stop });
    requestAnimationFrame(() => {
      if (sessions.get(id)?.port !== port) return;
      const target = document.getElementById(id);
      const resource = document.getElementById(request2.resource || "");
      if (!(target instanceof HTMLIFrameElement) || resource?.getAttribute("type") !== "application/x-pixel3d") {
        fail("Missing game frame or compiled Pixel 3D resource");
        return;
      }
      frame = target;
      frame.setAttribute("sandbox", "allow-scripts");
      port.onmessage = ({ data }) => {
        if (sessions.get(id)?.port !== port) return;
        if (data.event === "error") return fail(String(data.detail));
        if (data.event === "ready") clearTimeout(timeout);
        notify2(data.event, data.detail ?? "");
      };
      frame.onload = () => {
        if (!frame?.contentWindow) return;
        frame.onload = null;
        frame.contentWindow.postMessage({ type: "pixel3d-session", request: snapshot }, "*", [channel.port2]);
      };
      const source = resource.getAttribute("data-src");
      if (source) {
        const url = new URL(source, document.baseURI);
        if (url.origin !== location.origin || !["http:", "https:"].includes(url.protocol)) {
          fail("Pixel 3D resource must be hosted on the same site");
          return;
        }
        frame.src = url.href;
        return;
      }
      try {
        const bytes = Uint8Array.from(atob(resource.textContent || ""), (c) => c.charCodeAt(0));
        frame.srcdoc = new TextDecoder().decode(bytes);
      } catch {
        fail("Invalid Pixel 3D resource");
      }
    });
  }

  // src/pixel3d/enhanced_lighting.ts
  var TILE = 4;
  var GLASS_TINT = 15780225;
  var FALLBACK_HAZE = 4798522;
  function viewOf(camera, dirX, dirY, fov, rowOrigin) {
    const pitch = (camera.pitch ?? 0) * Math.PI / 180;
    return {
      x: camera.x,
      y: camera.y,
      z: camera.height ?? 0.5,
      dirX,
      dirY,
      cp: Math.cos(pitch),
      sp: Math.sin(pitch),
      fov,
      rowOrigin
    };
  }
  function blendColor(color, tint, alpha) {
    const red = color & 255, green = color >>> 8 & 255, blue = color >>> 16 & 255;
    return (4278190080 | red + ((tint & 255) - red) * alpha | green + ((tint >>> 8 & 255) - green) * alpha << 8 | blue + ((tint >>> 16 & 255) - blue) * alpha << 16) >>> 0;
  }
  function addColor(color, glow) {
    return (4278190080 | Math.min(255, (color & 255) + (glow & 255)) | Math.min(255, (color >>> 8 & 255) + (glow >>> 8 & 255)) << 8 | Math.min(255, (color >>> 16 & 255) + (glow >>> 16)) << 16) >>> 0;
  }
  function mixGlow(a, b, weight) {
    const other = 4 - weight;
    return (a & 16711935) * other + (b & 16711935) * weight >>> 2 & 16711935 | (a & 65280) * other + (b & 65280) * weight >>> 2 & 65280;
  }
  function blur(source, target, width, height, horizontal) {
    const stride = horizontal ? 1 : width;
    const length = horizontal ? width : height;
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        const i = y * width + x, position = horizontal ? x : y;
        const a = position > 1 ? source[i - 2 * stride] : 0;
        const b = position > 0 ? source[i - stride] : 0;
        const c = source[i];
        const d = position + 1 < length ? source[i + stride] : 0;
        const e = position + 2 < length ? source[i + 2 * stride] : 0;
        const rb = (a & 16711935) + 2 * (b & 16711935) + 4 * (c & 16711935) + 2 * (d & 16711935) + (e & 16711935) >>> 0;
        const green = ((a >>> 8 & 255) + 2 * (b >>> 8 & 255) + 4 * (c >>> 8 & 255) + 2 * (d >>> 8 & 255) + (e >>> 8 & 255)) / 10;
        target[i] = (rb & 65535) / 10 | (green | 0) << 8 | ((rb >>> 16) / 10 | 0) << 16;
      }
    }
  }
  function makeGlass(thing, size) {
    const angle = (thing.angle ?? 0) * Math.PI / 180;
    const pitch = (thing.pitch ?? 0) * Math.PI / 180;
    const c = Math.cos(angle), s = Math.sin(angle), cp = Math.cos(pitch), sp = Math.sin(pitch);
    const scale = thing.scale ?? 1;
    return {
      x: thing.x,
      y: thing.y,
      z: thing.z ?? 0,
      ax: c * cp,
      ay: s * cp,
      az: -sp,
      bx: -s,
      by: c,
      halfA: size[0] * scale / 2,
      halfB: size[1] * scale / 2,
      scale
    };
  }
  var EnhancedLighting = class {
    constructor() {
      this.tileWidth = 0;
      this.tileHeight = 0;
      this.width = 0;
      this.height = 0;
      this.scratch = new Uint32Array(0);
      this.glow = new Uint32Array(0);
      this.paneDepth = new Float64Array(0);
      this.paneAlpha = new Uint8Array(0);
      this.panes = [];
      this.shadowCache = [];
      this.shadowList = [];
      this.emission = { width: 0, pixels: new Int32Array(0), depths: new Float64Array(0), colors: new Uint32Array(0) };
    }
    begin(width, height) {
      if (this.width !== width || this.height !== height) {
        this.width = width;
        this.height = height;
        this.tileWidth = Math.ceil(width / TILE);
        this.tileHeight = Math.ceil(height / TILE);
        const count = this.tileWidth * this.tileHeight;
        this.emission = {
          width: this.tileWidth,
          pixels: new Int32Array(count),
          depths: new Float64Array(count),
          colors: new Uint32Array(count)
        };
        this.scratch = new Uint32Array(count);
        this.glow = new Uint32Array(count);
        this.paneDepth = new Float64Array(count);
        this.paneAlpha = new Uint8Array(count);
      }
      this.panes.length = 0;
      this.paneDepth.fill(Infinity);
      this.paneAlpha.fill(0);
      this.emission.colors.fill(0);
      return this.emission;
    }
    rememberGlass(thing, model) {
      if (model.glass && (thing.dissolve ?? 0) < 1) this.panes.push(makeGlass(thing, model.glass));
    }
    /** The backdrop is composed while its own depth is still available. */
    backdrop(buffer, depth) {
      if (this.buildGlow(depth)) this.combine(buffer, depth, true, 0);
      this.emission.colors.fill(0);
    }
    buildGlow(depth) {
      const { colors, pixels, depths } = this.emission;
      let any = false;
      for (let i = 0; i < colors.length; i++) {
        if (!colors[i]) continue;
        if (depth[pixels[i]] !== depths[i]) colors[i] = 0;
        else any = true;
      }
      if (!any) return false;
      blur(colors, this.scratch, this.tileWidth, this.tileHeight, true);
      blur(this.scratch, this.glow, this.tileWidth, this.tileHeight, false);
      return true;
    }
    finish(buffer, depth, camera, dirX, dirY, fov, rowOrigin, world, things, models, horizon) {
      const view = viewOf(camera, dirX, dirY, fov, rowOrigin);
      if (world) this.shadows(buffer, depth, view, world, things, models);
      for (const pane of this.panes) this.tintPane(view, pane);
      const haze = world ? Math.max(0, Math.min(1, (Math.abs(dirX) - 0.35) / 0.4)) * Math.max(0, Math.min(1, (0.8 - Math.abs(view.sp)) / 0.25)) : 0;
      this.combine(buffer, depth, this.buildGlow(depth), haze, horizon);
    }
    prepareDeferred(depth, camera, dirX, dirY, fov, rowOrigin, world, things, models, horizon) {
      const view = viewOf(camera, dirX, dirY, fov, rowOrigin);
      for (const pane of this.panes) this.tintPane(view, pane);
      const { colors, pixels, depths } = this.emission;
      for (let i = 0; i < colors.length; i++) {
        if (colors[i] && depth[pixels[i]] !== depths[i]) colors[i] = 0;
      }
      return {
        emission: this.emission,
        tileWidth: this.tileWidth,
        tileHeight: this.tileHeight,
        paneDepth: this.paneDepth,
        paneAlpha: this.paneAlpha,
        shadows: world ? this.shadowPlanes(world, things, models) : [],
        haze: world ? Math.max(0, Math.min(1, (Math.abs(dirX) - 0.35) / 0.4)) * Math.max(0, Math.min(1, (0.8 - Math.abs(view.sp)) / 0.25)) : 0,
        horizon: horizon ?? FALLBACK_HAZE
      };
    }
    combine(buffer, depth, bloom, haze, horizon) {
      const width = this.width, height = this.height;
      const hazeTint = horizon ?? FALLBACK_HAZE;
      const glass = this.panes.length > 0;
      if (!glass && !bloom && !haze) return;
      const tileWidth = this.tileWidth;
      for (let y = 0; y < height; y++) {
        const row = y * width, blockY = y >> 2, tileRow = blockY * tileWidth;
        const nextRow = Math.min(this.tileHeight - 1, blockY + 1) * tileWidth;
        const yWeight = y & 3;
        let nearGlow = bloom ? mixGlow(this.glow[tileRow], this.glow[nextRow], yWeight) : 0;
        for (let left = 0; left < width; left += TILE) {
          const blockX = left >> 2, tile = tileRow + blockX;
          const nextX = Math.min(tileWidth - 1, blockX + 1);
          const startGlow = nearGlow;
          const farGlow = bloom ? mixGlow(this.glow[tileRow + nextX], this.glow[nextRow + nextX], yWeight) : 0;
          nearGlow = farGlow;
          const tint = glass ? this.paneAlpha[tile] : 0;
          if (!startGlow && !farGlow && !tint && !haze) continue;
          const paneDepth = tint ? this.paneDepth[tile] : Infinity;
          const end = row + Math.min(width, left + TILE);
          for (let i = row + left; i < end; i++) {
            let pixel = buffer[i];
            const distance = depth[i];
            if (haze && distance > 22 && distance < Infinity) {
              pixel = blendColor(pixel, hazeTint, haze * Math.min(0.3, (distance - 22) * 8e-3));
            }
            if (distance > paneDepth + 1e-5) pixel = blendColor(pixel, GLASS_TINT, tint / 255);
            const glow = startGlow || farGlow ? mixGlow(startGlow, farGlow, i - row - left) : 0;
            buffer[i] = glow ? addColor(pixel, glow) : pixel;
          }
        }
      }
    }
    bounds(view, plane, cell) {
      const corners = [];
      for (const [a, b] of [[-1, -1], [1, -1], [1, 1], [-1, 1]]) {
        const dx = plane.x - view.x + a * plane.ax * plane.halfA + b * plane.bx * plane.halfB;
        const dy = plane.y - view.y + a * plane.ay * plane.halfA + b * plane.by * plane.halfB;
        const dz = plane.z - view.z + a * plane.az * plane.halfA;
        const heading = dx * view.dirX + dy * view.dirY;
        corners.push([-dx * view.dirY + dy * view.dirX, dz * view.cp - heading * view.sp, heading * view.cp + dz * view.sp]);
      }
      let left = Infinity, right = -Infinity, top = Infinity, bottom = -Infinity;
      const near = 0.1;
      for (let i = 0; i < 4; i++) {
        let [side, up, forward] = corners[i];
        if (forward < near) continue;
        for (let neighbor = -1; neighbor <= 1; neighbor += 2) {
          left = Math.min(left, this.width / 2 * (1 + side / (forward * view.fov)));
          right = Math.max(right, this.width / 2 * (1 + side / (forward * view.fov)));
          top = Math.min(top, view.rowOrigin - up / forward * this.height - 0.5);
          bottom = Math.max(bottom, view.rowOrigin - up / forward * this.height - 0.5);
          const [nextSide, nextUp, nextForward] = corners[(i + neighbor + 4) % 4];
          if (nextForward >= near) continue;
          const t = (near - forward) / (nextForward - forward);
          side += (nextSide - side) * t;
          up += (nextUp - up) * t;
          forward = near;
          left = Math.min(left, this.width / 2 * (1 + side / (forward * view.fov)));
          right = Math.max(right, this.width / 2 * (1 + side / (forward * view.fov)));
          top = Math.min(top, view.rowOrigin - up / forward * this.height - 0.5);
          bottom = Math.max(bottom, view.rowOrigin - up / forward * this.height - 0.5);
          [side, up, forward] = corners[i];
        }
      }
      const x0 = Math.max(0, Math.floor(left / cell));
      const y0 = Math.max(0, Math.floor(top / cell));
      const x1 = Math.min(Math.ceil(this.width / cell), Math.ceil(right / cell) + 1);
      const y1 = Math.min(Math.ceil(this.height / cell), Math.ceil(bottom / cell) + 1);
      if (x0 < x1 && y0 < y1) return [x0, y0, x1, y1];
    }
    tintPane(view, plane) {
      const bounds = this.bounds(view, plane, TILE);
      if (!bounds) return;
      const [left, top, right, bottom] = bounds;
      const nx = -plane.az * plane.by, ny = plane.az * plane.bx;
      const nz = plane.ax * plane.by - plane.ay * plane.bx;
      const ox = view.x - plane.x, oy = view.y - plane.y, oz = view.z - plane.z;
      const offset = -(ox * nx + oy * ny + oz * nz);
      const startA = ox * plane.ax + oy * plane.ay + oz * plane.az;
      const startB = ox * plane.bx + oy * plane.by;
      const edgeWidth = 0.26 * plane.scale;
      for (let y = top; y < bottom; y++) {
        const up = (view.rowOrigin - (y * TILE + TILE / 2) - 0.5) / this.height;
        const heading = view.cp - view.sp * up, rz = view.sp + view.cp * up;
        for (let x = left; x < right; x++) {
          const side = (2 * (x * TILE + TILE / 2) / this.width - 1) * view.fov;
          const rx = view.dirX * heading - view.dirY * side, ry = view.dirY * heading + view.dirX * side;
          const rate = rx * nx + ry * ny + rz * nz;
          const distance = offset / rate;
          const i = y * this.tileWidth + x;
          if (!(distance > 0.1 && distance < this.paneDepth[i])) continue;
          const a = startA + distance * (rx * plane.ax + ry * plane.ay + rz * plane.az);
          const b = startB + distance * (rx * plane.bx + ry * plane.by);
          const edge = Math.min(plane.halfA - Math.abs(a), plane.halfB - Math.abs(b));
          if (edge < 0) continue;
          const grazing = Math.max(0, 1 - Math.abs(rate));
          const rim = Math.max(0, 1 - edge / edgeWidth);
          this.paneDepth[i] = distance;
          this.paneAlpha[i] = 10 + 23 * grazing * grazing + (22 + 28 * grazing) * rim;
        }
      }
    }
    shadowPlanes(world, things, models) {
      var _a;
      const shadows = this.shadowList;
      shadows.length = 0;
      for (const thing of things) {
        const radius = thing.model && models[thing.model]?.contactShadow;
        if (!radius || thing.visible === false || (thing.dissolve ?? 0) >= 1 || thing.z === void 0) continue;
        let floor, onGlass = false;
        for (const pane of this.panes) {
          if (Math.abs(pane.az) > 0.01 || thing.z < pane.z - 0.05 || thing.z > pane.z + 1.65) continue;
          const dx = thing.x - pane.x, dy = thing.y - pane.y;
          if (Math.abs(dx * pane.ax + dy * pane.ay) <= pane.halfA && Math.abs(dx * pane.bx + dy * pane.by) <= pane.halfB) {
            floor = pane.z + 0.02;
            onGlass = true;
            break;
          }
        }
        if (floor === void 0) {
          const below = Math.floor(thing.z - 0.05);
          for (let z = below; z >= Math.max(0, below - 2); z--) {
            if (voxelGet(world, Math.floor(thing.x), Math.floor(thing.y), z)) {
              floor = z + 1;
              break;
            }
          }
        }
        if (floor === void 0) continue;
        const scale = thing.scale ?? 1, halfA = radius * scale, halfB = halfA * 0.77;
        const strength = 0.33 * Math.max(0, 1 - (thing.z - floor) * 0.6) * (1 - (thing.dissolve ?? 0));
        const index2 = shadows.length;
        const shadow = (_a = this.shadowCache)[index2] ?? (_a[index2] = { x: 0, y: 0, z: 0, halfA: 0, halfB: 0, strength: 0, onGlass: false });
        shadow.x = thing.x;
        shadow.y = thing.y;
        shadow.z = floor;
        shadow.halfA = halfA;
        shadow.halfB = halfB;
        shadow.strength = strength;
        shadow.onGlass = onGlass;
        shadows.push(shadow);
      }
      return shadows;
    }
    shadows(buffer, depth, view, world, things, models) {
      for (const shadow of this.shadowPlanes(world, things, models)) {
        const { x: shadowX, y: shadowY, z: floor, halfA, halfB, strength, onGlass } = shadow;
        const bounds = this.bounds(view, {
          x: shadowX,
          y: shadowY,
          z: floor,
          ax: 1,
          ay: 0,
          az: 0,
          bx: 0,
          by: 1,
          halfA,
          halfB,
          scale: 1
        }, 1);
        if (!bounds) continue;
        const [left, top, right, bottom] = bounds;
        for (let y = top; y < bottom; y++) {
          const up = (view.rowOrigin - y - 0.5) / this.height;
          const rz = view.sp + view.cp * up;
          const distance = (floor - view.z) / rz;
          if (!(distance > 0.1)) continue;
          const heading = view.cp - view.sp * up;
          for (let x = left; x < right; x++) {
            const i = y * this.width + x;
            if (onGlass ? depth[i] < distance - 0.02 : Math.abs(depth[i] - distance) > 0.055) continue;
            const side = (2 * x / this.width - 1) * view.fov;
            const dx = (view.x - shadowX + distance * (view.dirX * heading - view.dirY * side)) / halfA;
            const dy = (view.y - shadowY + distance * (view.dirY * heading + view.dirX * side)) / halfB;
            const fade = 1 - dx * dx - dy * dy;
            if (fade > 0) buffer[i] = blendColor(buffer[i], 1050891, fade * strength);
          }
        }
      }
    }
  };

  // src/pixel3d/model.ts
  function shade(color, factor) {
    return (4278190080 | Math.floor((color & 255) * factor) | Math.floor((color >>> 8 & 255) * factor) << 8 | Math.floor((color >>> 16 & 255) * factor) << 16) >>> 0;
  }
  function fragmentNoise(x, y) {
    const hash = Math.imul(Math.floor(x / 2), 73856093) ^ Math.imul(Math.floor(y / 2), 19349663);
    return (Math.imul(hash ^ hash >>> 13, 1274126177) >>> 0) / 4294967296;
  }
  var geometryCache = /* @__PURE__ */ new WeakMap();
  var modelStampBuffer = new Uint32Array(0);
  var modelRenderStamp = 0;
  function orderedBlocks(blocks) {
    let prev = blocks.length > 0 ? blocks[0].order ?? 0 : 0;
    let sorted = true;
    for (let i = 1; i < blocks.length; i++) {
      const cur = blocks[i].order ?? 0;
      if (cur < prev) {
        sorted = false;
        break;
      }
      prev = cur;
    }
    if (sorted) return blocks;
    return blocks.map((block, index2) => ({ block, index: index2, order: block.order ?? 0 })).sort((a, b) => a.order - b.order || a.index - b.index).map((item) => item.block);
  }
  function geometry(block) {
    let cached = geometryCache.get(block);
    if (!cached || block.from[0] !== cached.from[0] || block.from[1] !== cached.from[1] || block.from[2] !== cached.from[2] || block.size[0] !== cached.size[0] || block.size[1] !== cached.size[1] || block.size[2] !== cached.size[2]) {
      const [x, y, z] = block.from, [w, h, d] = block.size;
      cached = {
        from: [x, y, z],
        size: [w, h, d],
        max: [x + w, y + h, z + d],
        center: [x + w / 2, y + h / 2, z + d / 2]
      };
      geometryCache.set(block, cached);
    }
    return cached;
  }
  function renderModel(model, instance, camera, dirX, dirY, fovScale, width, height, buffer, depth, emission, haze = 0, hazeColor = 0) {
    const scale = instance.scale ?? 1;
    const dissolve = instance.dissolve ?? 0;
    if (!Number.isFinite(dissolve) || dissolve < 0 || dissolve > 1) throw new Error("Model dissolve must be between 0 and 1");
    if (!Number.isFinite(scale) || scale <= 0) throw new Error("Model scale must be finite and positive");
    if (![instance.x, instance.y, instance.z ?? 0, instance.angle ?? 0, instance.pitch ?? 0].every(Number.isFinite)) {
      throw new Error("Model position and angle must be finite");
    }
    if (dissolve === 1) return;
    const angle = (instance.angle ?? 0) * Math.PI / 180;
    const eye = camera.height ?? 0.5, pitch = (camera.pitch ?? 0) * Math.PI / 180;
    const cp = Math.cos(pitch), sp = Math.sin(pitch);
    const c = Math.cos(angle), s = Math.sin(angle);
    const tilt = instance.axisTilt ?? (instance.pitch ?? 0) * Math.PI / 180, axialScale = instance.axialScale ?? 1;
    const oriented = tilt !== 0 || axialScale !== 1;
    const tc = oriented ? Math.cos(tilt) : 1, ts = oriented ? Math.sin(tilt) : 0;
    const ox = camera.x - instance.x, oy = camera.y - instance.y;
    const origin = [(ox * c + oy * s) / scale, (-ox * s + oy * c) / scale, (eye - (instance.z ?? 0)) / scale];
    if (oriented) {
      const [x, , z] = origin;
      origin[0] = x * tc - z * ts;
      origin[2] = (x * ts + z * tc) / axialScale;
    }
    const totalPixels = width * height;
    if (modelStampBuffer.length < totalPixels) {
      modelStampBuffer = new Uint32Array(totalPixels);
      modelRenderStamp = 0;
    }
    modelRenderStamp = modelRenderStamp + 1 >>> 0;
    if (modelRenderStamp === 0) {
      modelStampBuffer.fill(0);
      modelRenderStamp = 1;
    }
    const currentStamp = modelRenderStamp;
    const blocks = orderedBlocks(model.blocks);
    for (const block of blocks) {
      const { max, center } = geometry(block);
      let left = width, right = 0, top = height, bottom = 0, clipped = false, frontCorners = 0;
      let outsideLeft = 0, outsideRight = 0, outsideTop = 0, outsideBottom = 0;
      for (let corner = 0; corner < 8; corner++) {
        let lx = (corner & 1 ? max[0] : block.from[0]) * scale;
        const ly = (corner & 2 ? max[1] : block.from[1]) * scale;
        let z = (corner & 4 ? max[2] : block.from[2]) * scale;
        if (oriented) {
          const x2 = lx, height2 = z * axialScale;
          lx = x2 * tc + height2 * ts;
          z = -x2 * ts + height2 * tc;
        }
        z += instance.z ?? 0;
        const x = instance.x + lx * c - ly * s - camera.x;
        const y = instance.y + lx * s + ly * c - camera.y;
        const forward = x * dirX + y * dirY;
        const d = forward * cp + (z - eye) * sp;
        const side = -x * dirY + y * dirX;
        const up = (z - eye) * cp - forward * sp;
        if (side < -d * fovScale - 1e-9) outsideLeft++;
        if (side > d * fovScale + 1e-9) outsideRight++;
        if (up > d * ((height >> 1) / height) + 1e-9) outsideTop++;
        if (up < -d * ((height - (height >> 1)) / height) - 1e-9) outsideBottom++;
        if (d <= 1e-3) {
          clipped = true;
          continue;
        }
        frontCorners++;
        const sx = width / 2 * (1 + side / (d * fovScale));
        const sy = (height >> 1) - up * height / d;
        left = Math.min(left, sx);
        right = Math.max(right, sx);
        top = Math.min(top, sy);
        bottom = Math.max(bottom, sy);
      }
      if (frontCorners === 0 || outsideLeft === 8 || outsideRight === 8 || outsideTop === 8 || outsideBottom === 8) continue;
      const color = haze > 0 ? blendColor(block.color, hazeColor, haze) : block.color;
      const colorX = shade(color, 0.8), colorY = shade(color, 0.65), colorZ = shade(color, 1);
      const emitter = emission && block.emissive ? emission : void 0;
      const emissiveColor = block.color & 16777215;
      const x0 = clipped ? 0 : Math.max(0, Math.floor(left));
      const x1 = clipped ? width : Math.min(width, Math.ceil(right));
      const y0 = clipped ? 0 : Math.max(0, Math.floor(top));
      const y1 = clipped ? height : Math.min(height, Math.ceil(bottom));
      for (let x = x0; x < x1; x++) {
        const cx = 2 * x / width - 1;
        for (let y = y0; y < y1; y++) {
          if (dissolve > 0 && fragmentNoise(x, y) < dissolve) continue;
          const v = ((height >> 1) - y - 0.5) / height;
          const rx = dirX * cp - dirY * fovScale * cx - dirX * sp * v;
          const ry = dirY * cp + dirX * fovScale * cx - dirY * sp * v;
          let rayX = (rx * c + ry * s) / scale;
          const rayY = (-rx * s + ry * c) / scale;
          let rayZ = (sp + cp * v) / scale;
          if (oriented) {
            const x2 = rayX;
            rayX = x2 * tc - rayZ * ts;
            rayZ = (x2 * ts + rayZ * tc) / axialScale;
          }
          let near = -Infinity, far = Infinity, face = 0, exitFace = 0, valid = true;
          for (let axis = 0; axis < 3; axis++) {
            const component = axis === 0 ? rayX : axis === 1 ? rayY : rayZ;
            if (Math.abs(component) < 1e-12) {
              if (origin[axis] < block.from[axis] || origin[axis] > max[axis]) valid = false;
            } else {
              const a = (block.from[axis] - origin[axis]) / component;
              const b = (max[axis] - origin[axis]) / component;
              const entry = Math.min(a, b);
              if (entry > near) {
                near = entry;
                face = axis;
              }
              if (Math.max(a, b) < far) {
                far = Math.max(a, b);
                exitFace = axis;
              }
            }
          }
          let curvedShade;
          if (block.shape === "sphere" || block.shape === "cylinder") {
            const px = origin[0] - center[0], py = origin[1] - center[1], pz = origin[2] - center[2];
            const sphere = block.shape === "sphere", radius = block.size[0] / 2;
            const a = rayX * rayX + rayY * rayY + (sphere ? rayZ * rayZ : 0);
            const b = px * rayX + py * rayY + (sphere ? pz * rayZ : 0);
            const k = px * px + py * py + (sphere ? pz * pz : 0) - radius * radius;
            if (a < 1e-20) {
              if (k > 0) valid = false;
            } else {
              const discriminant = b * b - a * k;
              if (discriminant < 0) valid = false;
              else {
                const root = Math.sqrt(discriminant);
                near = Math.max(near, (-b - root) / a);
                far = Math.min(far, (-b + root) / a);
              }
            }
            const distance = near > 1e-3 ? near : far;
            const nx = px + rayX * distance, ny = py + rayY * distance, nz = pz + rayZ * distance;
            const cap = !sphere && Math.abs(Math.abs(nz) - block.size[2] / 2) < 1e-7;
            const normalLength = sphere ? radius : Math.hypot(nx, ny);
            const light = cap ? nz > 0 ? 0.75 : -0.75 : (-0.4 * nx - 0.5 * ny + (sphere ? 0.75 * nz : 0)) / normalLength;
            curvedShade = 0.55 + 0.45 * Math.max(0, light);
          } else if (block.shape === "ramp") {
            const slope = block.size[2] / block.size[0];
            const offset = origin[2] - block.from[2] - slope * (origin[0] - block.from[0]);
            const rate = rayZ - slope * rayX;
            if (Math.abs(rate) < 1e-12) {
              if (offset > 0) valid = false;
            } else if (rate < 0 && -offset / rate > near) {
              near = -offset / rate;
              face = 3;
            } else if (rate > 0 && -offset / rate < far) {
              far = -offset / rate;
              exitFace = 3;
            }
          }
          const index2 = y * width + x;
          const hit = near > 1e-3 ? near : far;
          if (near <= 1e-3) face = exitFace;
          const eps = Math.max(1, hit) * 1e-5;
          const sameModel = modelStampBuffer[index2] === currentStamp;
          if (valid && far >= near && hit > 1e-3 && (sameModel ? hit <= depth[index2] + eps : hit < depth[index2])) {
            depth[index2] = sameModel ? Math.min(depth[index2], hit) : hit;
            modelStampBuffer[index2] = currentStamp;
            buffer[index2] = curvedShade !== void 0 ? shade(color, curvedShade) : face === 3 ? shade(color, 0.9) : face === 2 ? colorZ : face === 0 ? colorX : colorY;
            if (emitter) {
              const tile = (y >> 2) * emitter.width + (x >> 2);
              if (!emitter.colors[tile] || hit < emitter.depths[tile]) {
                emitter.depths[tile] = hit;
                emitter.pixels[tile] = index2;
                emitter.colors[tile] = emissiveColor;
              }
            }
          }
        }
      }
    }
  }

  // src/pixel3d_view.ts
  var FOV_SCALE = 0.66;
  var BG_TOP = 4280423440;
  var BG_BOTTOM = 4279635209;
  var GRID_MINOR = 4281738267;
  var GRID_MAJOR = 4283578152;
  var AXIS_X = 4284634111;
  var AXIS_Y = 4286309186;
  var AXIS_Z = 4294953016;
  var AXIS_HIGHLIGHT = 4294967295;
  var SHADOW_COLOR = 4278913296;
  var WIREFRAME_COLOR = 4278248959;
  var PLACE_PREVIEW_COLOR = 4279566137;
  function clamp(v, lo, hi) {
    const n = Number(v);
    return Number.isFinite(n) ? Math.max(lo, Math.min(hi, n)) : lo;
  }
  function packHex(hex) {
    const cleaned = String(hex || "").trim().toLowerCase();
    const safe = /^#[0-9a-f]{6}$/.test(cleaned) ? cleaned : "#68e1e8";
    const rgb2 = Number.parseInt(safe.slice(1), 16);
    return (4278190080 | (rgb2 & 255) << 16 | rgb2 & 65280 | rgb2 >> 16 & 255) >>> 0;
  }
  function compileModelSpec(spec) {
    const unit = clamp(spec.unit ?? 1, 1e-3, 4);
    const entries = [];
    const prims = Array.isArray(spec.primitives) ? spec.primitives : [];
    for (let i = 0; i < prims.length && entries.length < 256; i++) {
      const p = prims[i];
      if (!p || typeof p !== "object") continue;
      const kind = p.kind || "box";
      const color = packHex(p.color);
      const emissive = p.emissive ? true : void 0;
      const rawOrder = Number(p.order ?? 0);
      const order = Number.isFinite(rawOrder) ? Math.round(rawOrder) : 0;
      const id = p.id ?? i;
      if (kind === "box" || kind === "ramp") {
        const f = Array.isArray(p.from) ? p.from : [0, 0, 0];
        const s = Array.isArray(p.size) ? p.size : [1, 1, 1];
        const from = [Number(f[0] || 0) * unit, Number(f[1] || 0) * unit, Number(f[2] || 0) * unit];
        const size = [
          Math.max(1e-3, Number(s[0] || 1) * unit),
          Math.max(1e-3, Number(s[1] || 1) * unit),
          Math.max(1e-3, Number(s[2] || 1) * unit)
        ];
        entries.push({
          block: {
            from,
            size,
            color,
            ...kind === "ramp" ? { shape: "ramp" } : {},
            ...emissive ? { emissive } : {},
            ...order !== 0 ? { order } : {}
          },
          id,
          order,
          loadIndex: entries.length
        });
      } else {
        const c = Array.isArray(p.center) ? p.center : [0, 0, 0];
        const r = Math.max(1e-3, Number(p.radius || 1) * unit);
        const h = kind === "sphere" ? r * 2 : Math.max(1e-3, Number(p.height || 2) * unit);
        const cx = Number(c[0] || 0) * unit;
        const cy = Number(c[1] || 0) * unit;
        const cz = Number(c[2] || 0) * unit;
        entries.push({
          block: {
            from: [cx - r, cy - r, cz - h / 2],
            size: [r * 2, r * 2, h],
            color,
            shape: kind,
            ...emissive ? { emissive } : {},
            ...order !== 0 ? { order } : {}
          },
          id,
          order,
          loadIndex: entries.length
        });
      }
    }
    entries.sort((a, b) => a.order - b.order || a.loadIndex - b.loadIndex);
    const blocks = entries.map((e) => e.block);
    const ids = entries.map((e) => e.id);
    return {
      model: {
        blocks,
        ...spec.contact_shadow && spec.contact_shadow > 0 ? { contactShadow: clamp(spec.contact_shadow, 0.05, 4) } : {}
      },
      ids
    };
  }
  function buildCamera(yawDeg, pitchDeg, distance, targetZ, width, height) {
    const yaw = yawDeg * Math.PI / 180;
    const pitch = pitchDeg * Math.PI / 180;
    const dirX = Math.cos(yaw);
    const dirY = Math.sin(yaw);
    const cp = Math.cos(pitch);
    const sp = Math.sin(pitch);
    const aspect = width / Math.max(1, height);
    const fovScale = FOV_SCALE * (aspect / (16 / 10));
    return {
      x: -dirX * cp * distance,
      y: -dirY * cp * distance,
      height: targetZ - sp * distance,
      angle: yawDeg,
      pitch: pitchDeg,
      dirX,
      dirY,
      cp,
      sp,
      fovScale
    };
  }
  function projectPoint(wx, wy, wz, cam, width, height) {
    const dx = wx - cam.x;
    const dy = wy - cam.y;
    const dz = wz - cam.height;
    const forward = dx * cam.dirX + dy * cam.dirY;
    const d = forward * cam.cp + dz * cam.sp;
    if (d <= 0.05) return null;
    const side = -dx * cam.dirY + dy * cam.dirX;
    const up = dz * cam.cp - forward * cam.sp;
    return [width / 2 * (1 + side / (d * cam.fovScale)), (height >> 1) - up * height / d];
  }
  function drawLine(buffer, width, height, x0, y0, x1, y1, color) {
    let ix0 = Math.round(x0);
    let iy0 = Math.round(y0);
    const ix1 = Math.round(x1);
    const iy1 = Math.round(y1);
    const dx = Math.abs(ix1 - ix0);
    const dy = Math.abs(iy1 - iy0);
    const sx = ix0 < ix1 ? 1 : -1;
    const sy = iy0 < iy1 ? 1 : -1;
    let err = dx - dy;
    let guard = width + height + 16;
    while (guard-- > 0) {
      if (ix0 >= 0 && ix0 < width && iy0 >= 0 && iy0 < height) buffer[iy0 * width + ix0] = color;
      if (ix0 === ix1 && iy0 === iy1) break;
      const e2 = err * 2;
      if (e2 > -dy) {
        err -= dy;
        ix0 += sx;
      }
      if (e2 < dx) {
        err += dx;
        iy0 += sy;
      }
    }
  }
  function drawWireframe(buffer, block, inst, cam, width, height, color = WIREFRAME_COLOR) {
    const scale = inst.scale ?? 1;
    const angle = (inst.angle ?? 0) * Math.PI / 180;
    const tilt = (inst.pitch ?? 0) * Math.PI / 180;
    const c = Math.cos(angle);
    const s = Math.sin(angle);
    const tc = Math.cos(tilt);
    const ts = Math.sin(tilt);
    const max = [block.from[0] + block.size[0], block.from[1] + block.size[1], block.from[2] + block.size[2]];
    const corners = [];
    for (let corner = 0; corner < 8; corner++) {
      let lx = (corner & 1 ? max[0] : block.from[0]) * scale;
      const ly = (corner & 2 ? max[1] : block.from[1]) * scale;
      let lz = (corner & 4 ? max[2] : block.from[2]) * scale;
      if (tilt !== 0) {
        const rx = lx;
        lx = rx * tc + lz * ts;
        lz = -rx * ts + lz * tc;
      }
      const wx = inst.x + lx * c - ly * s;
      const wy = inst.y + lx * s + ly * c;
      const wz = (inst.z ?? 0) + lz;
      corners.push(projectPoint(wx, wy, wz, cam, width, height));
    }
    const edges = [
      [0, 1],
      [2, 3],
      [4, 5],
      [6, 7],
      [0, 2],
      [1, 3],
      [4, 6],
      [5, 7],
      [0, 4],
      [1, 5],
      [2, 6],
      [3, 7]
    ];
    for (const [a, b] of edges) {
      const pa = corners[a];
      const pb = corners[b];
      if (pa && pb) drawLine(buffer, width, height, pa[0], pa[1], pb[0], pb[1], color);
    }
  }
  function drawFilledDisc(buffer, width, height, cx, cy, r, color) {
    const ir = Math.max(1, Math.round(r));
    const icx = Math.round(cx);
    const icy = Math.round(cy);
    const r2 = ir * ir;
    for (let dy = -ir; dy <= ir; dy++) {
      const py = icy + dy;
      if (py < 0 || py >= height) continue;
      const row = py * width;
      for (let dx = -ir; dx <= ir; dx++) {
        if (dx * dx + dy * dy > r2) continue;
        const px = icx + dx;
        if (px >= 0 && px < width) buffer[row + px] = color;
      }
    }
  }
  function drawFilledRect(buffer, width, height, cx, cy, half, color) {
    const h = Math.max(1, Math.round(half));
    const icx = Math.round(cx);
    const icy = Math.round(cy);
    for (let dy = -h; dy <= h; dy++) {
      const py = icy + dy;
      if (py < 0 || py >= height) continue;
      const row = py * width;
      for (let dx = -h; dx <= h; dx++) {
        const px = icx + dx;
        if (px >= 0 && px < width) buffer[row + px] = color;
      }
    }
  }
  function drawThickLine(buffer, width, height, x0, y0, x1, y1, thickness, color) {
    if (thickness <= 1) {
      drawLine(buffer, width, height, x0, y0, x1, y1, color);
      return;
    }
    const r = Math.floor(thickness / 2);
    for (let oy = -r; oy <= r; oy++) {
      for (let ox = -r; ox <= r; ox++) {
        if (Math.abs(ox) + Math.abs(oy) <= r + 1) {
          drawLine(buffer, width, height, x0 + ox, y0 + oy, x1 + ox, y1 + oy, color);
        }
      }
    }
  }
  function localToWorldDir(lx, ly, lz, angleDeg, pitchDeg) {
    const angle = angleDeg * Math.PI / 180;
    const tilt = pitchDeg * Math.PI / 180;
    const c = Math.cos(angle);
    const s = Math.sin(angle);
    const tc = Math.cos(tilt);
    const ts = Math.sin(tilt);
    let x = lx;
    let z = lz;
    if (tilt !== 0) {
      x = lx * tc + lz * ts;
      z = -lx * ts + lz * tc;
    }
    return [x * c - ly * s, x * s + ly * c, z];
  }
  function projectGizmoAxes(gizmo, cam, width, height) {
    if (!gizmo || gizmo.mode === "none") return [];
    const o = gizmo.origin || [0, 0, 0];
    const o2 = projectPoint(o[0], o[1], o[2], cam, width, height);
    if (!o2) return [];
    const axisLen = clamp(gizmo.size ?? 0.72, 0.25, 3);
    const ang = gizmo.angle ?? 0;
    const pit = gizmo.pitch ?? 0;
    const defs = [
      { axis: "x", dir: localToWorldDir(1, 0, 0, ang, pit), color: AXIS_X },
      { axis: "y", dir: localToWorldDir(0, 1, 0, ang, pit), color: AXIS_Y },
      { axis: "z", dir: localToWorldDir(0, 0, 1, ang, pit), color: AXIS_Z }
    ];
    const out = [];
    for (const d of defs) {
      const t2 = projectPoint(
        o[0] + d.dir[0] * axisLen,
        o[1] + d.dir[1] * axisLen,
        o[2] + d.dir[2] * axisLen,
        cam,
        width,
        height
      );
      if (t2) {
        out.push({ axis: d.axis, color: d.color, ox: o2[0], oy: o2[1], tx: t2[0], ty: t2[1], axisLen });
      }
    }
    return out;
  }
  function drawGizmo(buffer, width, height, gizmo, cam, activeAxis) {
    const axes = projectGizmoAxes(gizmo, cam, width, height);
    if (axes.length === 0) return;
    const scalePx = Math.max(1, width / 320);
    const thickness = Math.max(2, Math.round(1.6 * scalePx));
    const tipSize = Math.max(3, Math.round(3.6 * scalePx));
    for (const a of axes) {
      const isActive = activeAxis === a.axis;
      const col = isActive ? AXIS_HIGHLIGHT : a.color;
      drawThickLine(buffer, width, height, a.ox, a.oy, a.tx, a.ty, isActive ? thickness + 1 : thickness, col);
      if (gizmo.mode === "resize") {
        drawFilledRect(buffer, width, height, a.tx, a.ty, tipSize, col);
        if (isActive) {
          drawFilledRect(buffer, width, height, a.tx, a.ty, Math.max(1, tipSize - Math.round(scalePx)), a.color);
        }
      } else {
        const dx = a.tx - a.ox;
        const dy = a.ty - a.oy;
        const len = Math.hypot(dx, dy);
        if (len > 4) {
          const ux = dx / len;
          const uy = dy / len;
          const headLen = Math.min(len * 0.45, Math.max(6, 7.5 * scalePx));
          const headW = Math.max(3, 4.2 * scalePx);
          const bx = a.tx - ux * headLen;
          const by = a.ty - uy * headLen;
          const lx = bx - uy * headW;
          const ly = by + ux * headW;
          const rx = bx + uy * headW;
          const ry = by - ux * headW;
          const steps = Math.max(4, Math.ceil(headLen));
          for (let s = 0; s <= steps; s++) {
            const f = s / steps;
            const x1 = lx + (a.tx - lx) * f;
            const y1 = ly + (a.ty - ly) * f;
            const x2 = rx + (a.tx - rx) * f;
            const y2 = ry + (a.ty - ry) * f;
            drawThickLine(buffer, width, height, x1, y1, x2, y2, Math.max(1, Math.round(scalePx * 0.9)), col);
          }
        } else {
          drawFilledDisc(buffer, width, height, a.tx, a.ty, tipSize, col);
        }
      }
    }
    drawFilledDisc(buffer, width, height, axes[0].ox, axes[0].oy, Math.max(2, Math.round(2.4 * scalePx)), AXIS_HIGHLIGHT);
  }
  function drawStage(buffer, depth, cam, width, height, showGrid, showAxes, shadows) {
    const halfH = height >> 1;
    const invW2 = 2 / width * cam.fovScale;
    for (let y = 0; y < height; y++) {
      const bg = blendColor(BG_TOP, BG_BOTTOM, y / Math.max(1, height - 1));
      const row = y * width;
      const v = (halfH - y - 0.5) / height;
      const rz = cam.sp + cam.cp * v;
      const hitFloor = Math.abs(rz) > 1e-6 && -cam.height / rz > 0.05;
      const floorDist = hitFloor ? -cam.height / rz : Infinity;
      if (!hitFloor || floorDist >= 28) {
        buffer.fill(bg, row, row + width);
        depth.fill(Infinity, row, row + width);
        continue;
      }
      const heading = cam.cp - cam.sp * v;
      const side0 = -cam.fovScale;
      let wx = cam.x + (cam.dirX * heading - cam.dirY * side0) * floorDist;
      let wy = cam.y + (cam.dirY * heading + cam.dirX * side0) * floorDist;
      const dwx = -cam.dirY * invW2 * floorDist;
      const dwy = cam.dirX * invW2 * floorDist;
      for (let x = 0; x < width; x++) {
        const idx = row + x;
        let color = bg;
        let pixelDepth = Infinity;
        if (Math.abs(wx) <= 4.02 && Math.abs(wy) <= 4.02) {
          const fade = Math.max(0, 1 - Math.hypot(wx, wy) / 5.4);
          if (showGrid) {
            const gx = Math.abs(wx - Math.round(wx));
            const gy = Math.abs(wy - Math.round(wy));
            const subX = Math.abs(wx * 2 - Math.round(wx * 2));
            const subY = Math.abs(wy * 2 - Math.round(wy * 2));
            if (showAxes && Math.abs(wy) < 0.032 && wx >= -0.02) {
              color = blendColor(bg, AXIS_X, 0.85 * fade);
              pixelDepth = floorDist;
            } else if (showAxes && Math.abs(wx) < 0.032 && wy >= -0.02) {
              color = blendColor(bg, AXIS_Y, 0.85 * fade);
              pixelDepth = floorDist;
            } else if (gx < 0.028 || gy < 0.028) {
              color = blendColor(bg, GRID_MAJOR, 0.72 * fade);
              pixelDepth = floorDist;
            } else if (subX < 0.022 || subY < 0.022) {
              color = blendColor(bg, GRID_MINOR, 0.42 * fade);
              pixelDepth = floorDist;
            }
          }
          for (const sh of shadows) {
            const sdx = (wx - sh.x) / sh.r;
            const sdy = (wy - sh.y) / (sh.r * 0.82);
            const sfade = 1 - sdx * sdx - sdy * sdy;
            if (sfade > 0) {
              color = blendColor(color, SHADOW_COLOR, sfade * sh.strength);
              if (pixelDepth === Infinity) pixelDepth = floorDist;
            }
          }
        }
        buffer[idx] = color;
        depth[idx] = pixelDepth;
        wx += dwx;
        wy += dwy;
      }
    }
    if (showAxes) {
      const a = projectPoint(0, 0, 0, cam, width, height);
      const b = projectPoint(0, 0, 2.2, cam, width, height);
      if (a && b) drawLine(buffer, width, height, a[0], a[1], b[0], b[1], AXIS_Z);
    }
  }
  var lastScenes = /* @__PURE__ */ new Map();
  var mountedViews = /* @__PURE__ */ new Map();
  function resizeView(view, width, height) {
    if (view.width === width && view.height === height) return;
    view.width = width;
    view.height = height;
    view.canvas.width = width;
    view.canvas.height = height;
    view.ctx2d.imageSmoothingEnabled = false;
    view.buffer = new Uint32Array(width * height);
    view.depth = new Float64Array(width * height);
    view.image = new ImageData(new Uint8ClampedArray(view.buffer.buffer), width, height);
  }
  function renderSceneToView(view, scene) {
    const width = Math.max(80, Math.min(1920, Math.round(scene.width ?? 320)));
    const height = Math.max(60, Math.min(1200, Math.round(scene.height ?? 200)));
    resizeView(view, width, height);
    if (!view.dragging && scene.camera) {
      if (scene.camera.yaw !== void 0) view.yaw = Number(scene.camera.yaw);
      if (scene.camera.pitch !== void 0) view.pitch = Number(scene.camera.pitch);
      if (scene.camera.zoom !== void 0) view.zoom = Number(scene.camera.zoom);
    }
    const targetZ = Number(scene.camera?.target_z ?? 0.85);
    const cam = buildCamera(view.yaw, view.pitch, view.zoom, targetZ, width, height);
    const shadows = [];
    for (const m of scene.models || []) {
      if (m.contact_shadow && m.contact_shadow > 0) {
        const dissolve = clamp(m.dissolve ?? 0, 0, 1);
        const scale = clamp(m.scale ?? 1, 0.05, 8);
        const z = Number(m.z ?? 0);
        const strength = 0.38 * Math.max(0, 1 - Math.max(0, z) * 0.45) * (1 - dissolve);
        if (strength > 0.01) {
          shadows.push({ x: Number(m.x ?? 0), y: Number(m.y ?? 0), r: m.contact_shadow * scale, strength });
        }
      }
    }
    drawStage(view.buffer, view.depth, cam, width, height, scene.grid !== false, scene.axes !== false, shadows);
    const showGlow = scene.glow !== false;
    const emission = showGlow ? view.lighting.begin(width, height) : void 0;
    const wireframes = [];
    for (const spec of scene.models || []) {
      const compiled = compileModelSpec(spec);
      const inst = {
        x: Number(spec.x ?? 0),
        y: Number(spec.y ?? 0),
        z: Number(spec.z ?? 0),
        angle: Number(spec.angle ?? 0),
        pitch: Number(spec.pitch ?? 0),
        scale: clamp(spec.scale ?? 1, 0.05, 8),
        dissolve: clamp(spec.dissolve ?? 0, 0, 1)
      };
      renderModel(
        compiled.model,
        inst,
        cam,
        cam.dirX,
        cam.dirY,
        cam.fovScale,
        width,
        height,
        view.buffer,
        view.depth,
        spec.pickable === false ? void 0 : emission
      );
      if (spec.selected_id !== void 0 && spec.selected_id !== null && spec.selected_id !== -1) {
        const idx = compiled.ids.findIndex((id) => String(id) === String(spec.selected_id));
        if (idx >= 0) wireframes.push({ block: compiled.model.blocks[idx], inst });
      }
    }
    if (showGlow) {
      view.lighting.finish(view.buffer, view.depth, cam, cam.dirX, cam.dirY, cam.fovScale, height >> 1, void 0, [], {});
    }
    for (const wf of wireframes) {
      drawWireframe(view.buffer, wf.block, wf.inst, cam, width, height);
    }
    if (scene.place_preview && view.hoverPreview) {
      drawWireframe(view.buffer, view.hoverPreview.block, view.hoverPreview.inst, cam, width, height, PLACE_PREVIEW_COLOR);
    }
    if (scene.gizmo && scene.gizmo.mode !== "none") {
      const activeAxis = view.gizmoDrag ? view.gizmoDrag.axis : view.hoveredAxis;
      drawGizmo(view.buffer, width, height, scene.gizmo, cam, activeAxis);
    }
    view.ctx2d.putImageData(view.image, 0, 0);
    view.renderedScene = scene;
    view.renderedMemo = view.canvas.dataset.runeMemo;
    view.canvas.dataset.renderedYaw = String(Math.round(view.yaw));
    view.canvas.dataset.renderedPitch = String(Math.round(view.pitch));
    if (scene.hud !== void 0 && typeof document !== "undefined") {
      const hud = document.querySelector(`[data-pixel3d-hud="${view.id}"]`);
      if (hud) hud.textContent = String(scene.hud);
    }
  }
  function drawPixel3DView(viewId, scene) {
    const id = String(viewId || "main");
    if (!scene || typeof scene !== "object") return;
    lastScenes.set(id, scene);
    if (typeof document === "undefined") return;
    const mounted = mountedViews.get(id);
    if (mounted && mounted.canvas.isConnected) {
      if (!scene.place_preview) mounted.hoverPreview = null;
      if (!scene.gizmo || scene.gizmo.mode === "none") mounted.hoveredAxis = null;
      renderSceneToView(mounted, scene);
    }
  }

  // src/statement.ts
  var previews = /* @__PURE__ */ new WeakMap();
  function browserAction(s, locals) {
    const match = /^(audio[.]preview[.]([a-z_]+)|webllm[.]([a-z_]+)|midi[.]([a-z_]+)|pixel3d[.]session|file[.]read_text|clipboard[.]read_text|scroll[.]reveal|scroll[.]into_view|pointer[.]capture|focus)\((.*)\)$/.exec(s);
    if (!match) return false;
    const scope = buildScope(locals, s);
    const args = match[5].trim() ? splitTopLevel2(match[5], ",").map((arg) => evaluateExpression2(arg, scope)) : [];
    const context = ctx();
    if (match[3] !== void 0) return runWebLlmAction(match[3], args);
    if (match[4] !== void 0) return runMidiAction(match[4], args);
    if (match[1] === "pixel3d.session") {
      pixel3DSession(String(args[0]), args[1], (event, detail) => withContext(context, () => {
        context.app.invokeAction(String(args[2]), [event, detail]);
        context.app.render();
      }));
      return true;
    }
    if (match[1] === "clipboard.read_text") {
      const send = (result) => withContext(context, () => {
        context.app.invokeAction(String(args[0]), [result, ...args.slice(1)]);
        context.app.render();
      });
      if (typeof navigator !== "undefined" && typeof navigator.clipboard?.readText === "function") {
        void navigator.clipboard.readText().then(send, () => send(null));
      } else {
        send(null);
      }
      return true;
    }
    if (match[1] === "scroll.into_view") {
      if (typeof document !== "undefined") requestAnimationFrame(() => {
        document.getElementById(String(args[0]))?.scrollIntoView({ behavior: "smooth", block: "start" });
      });
      return true;
    }
    if (match[1] === "file.read_text") {
      const input = typeof document === "undefined" ? null : document.getElementById(String(args[0]));
      const file = input && input instanceof HTMLInputElement ? input.files?.[0] : void 0;
      if (file && input instanceof HTMLInputElement) {
        input.value = "";
        const send = (result) => withContext(context, () => context.app.invokeAction(String(args[1]), [result, args[2]]));
        void file.text().then(send, () => send(null));
      }
      return true;
    }
    if (match[1] === "scroll.reveal") {
      if (typeof document !== "undefined") requestAnimationFrame(() => {
        const container = document.getElementById(String(args[0]));
        if (!container) return;
        const anchor = container.querySelector(String(args[1]));
        const fraction = Math.min(1, Math.max(0, Number(args[2]) || 0));
        const top = anchor ? container.scrollTop + anchor.getBoundingClientRect().top - container.getBoundingClientRect().top : Number(args[3]) || 0;
        container.scrollTop = top - container.clientHeight * fraction;
      });
      return true;
    }
    if (match[1] === "pointer.capture") {
      const element = typeof document === "undefined" ? null : document.getElementById(String(args[0]));
      const id = Number(args[1]);
      try {
        element?.setPointerCapture?.(id);
      } catch (error) {
        if (!(error instanceof DOMException) || error.name !== "NotFoundError") throw error;
      }
      return true;
    }
    if (match[1] === "focus") {
      if (typeof document !== "undefined") requestAnimationFrame(() => document.getElementById(String(args[0]))?.focus());
      return true;
    }
    if (typeof document === "undefined") return true;
    let preview = previews.get(context.app);
    if (!preview) {
      preview = new AudioPreview();
      previews.set(context.app, preview);
    }
    switch (match[2]) {
      case "configure":
        preview.configure(args[0] ?? {}, Number(args[1]), Number(args[2]), String(args[3] ?? ""));
        break;
      case "note":
        preview.note(args[0], Number(args[1]));
        break;
      case "hold":
        preview.hold(String(args[0]), args[1]);
        break;
      case "release":
        preview.release(String(args[0]));
        break;
      case "mute":
        preview.mute(Array.isArray(args[0]) ? args[0].map(String) : []);
        break;
      case "steps":
        preview.updateSteps(
          args[0],
          args[1] !== void 0 ? Number(args[1]) : void 0
        );
        break;
      case "play": {
        const action = typeof args[1] === "string" ? args[1] : void 0;
        preview.play(args[0], action ? (step, phase) => withContext(context, () => context.app.invokeAction(action, [step, phase])) : void 0);
        break;
      }
      case "on_suspend":
        preview.onSuspend((reason) => withContext(context, () => context.app.invokeAction(String(args[0]), [reason])));
        break;
      case "stop_loop":
        preview.stopLoop();
        break;
      case "stop":
        preview.stop();
        break;
      default:
        throw new Error(`Unknown audio preview action: ${match[2]}`);
    }
    return true;
  }
  function assignPath2(pathExpr, value, locals) {
    const segments = splitPathSegments2(pathExpr);
    if (!segments.length) return;
    const baseKey = segments[0];
    if (value == null && ctx().guppieNumericState?.has(pathExpr) && !Object.prototype.hasOwnProperty.call(locals, baseKey)) {
      throw new Error(`cannot assign missing value to ${pathExpr}`);
    }
    if (!ctx().logicState && moduleState(baseKey)) throw new Error(`Module state is read-only outside its actions: ${baseKey}`);
    let current;
    if (locals && Object.prototype.hasOwnProperty.call(locals, baseKey)) {
      current = locals[baseKey];
      if (segments.length === 1) {
        locals[baseKey] = value;
        entitiesChanged(value);
        return;
      }
    } else {
      const state = ctx().logicState ?? ctx().app.state;
      if (ctx().logicOwner?.startsWith("@") && (baseKey === "id" || baseKey === "__type")) {
        throw new Error(`Entity identity is immutable: ${baseKey}`);
      }
      if (ctx().logicState && !Object.prototype.hasOwnProperty.call(state, baseKey)) throw new Error(`Undeclared scoped state: ${baseKey}`);
      current = state[baseKey];
      if (segments.length === 1) {
        state[baseKey] = value;
        ctx().stateVersion = (ctx().stateVersion || 0) + 1;
        entitiesChanged(value);
        return;
      }
    }
    for (let i = 1; i < segments.length - 1; i += 1) {
      const segment = segments[i];
      const scopeValue2 = buildScope(locals, pathExpr);
      if (Array.isArray(current) && segment.startsWith("[].(") && segment.endsWith(")")) {
        const condition = segment.slice(4, -1);
        const match = current.find((item) => {
          const innerScope = Object.assign({}, scopeValue2, { it: item });
          return Boolean(evaluateExpression2(condition, innerScope, 0));
        });
        if (match !== void 0) {
          current = match;
          continue;
        } else return;
      } else if (segment.startsWith("[") && segment.endsWith("]")) {
        const innerExpr = segment.slice(1, -1);
        const lookup = evaluateExpression2(innerExpr, scopeValue2, 0);
        const key2 = Array.isArray(current) ? Number(lookup) : valueToString2(lookup);
        if (current[key2] === void 0) {
          current[key2] = {};
        }
        current = current[key2];
      } else {
        const key2 = segment;
        checkGuppieModelReference(current, key2);
        if (current[key2] === void 0) {
          current[key2] = {};
        }
        current = current[key2];
      }
    }
    const finalRawKey = segments[segments.length - 1];
    if (current && typeof current === "object" && "__type" in current && (finalRawKey === "id" || finalRawKey === "__type")) throw new Error(`Entity identity is immutable: ${finalRawKey}`);
    const scopeValue = buildScope(locals, pathExpr);
    if (Array.isArray(current) && finalRawKey.startsWith("[].(") && finalRawKey.endsWith(")")) {
      const condition = finalRawKey.slice(4, -1);
      const index2 = current.findIndex((item) => {
        const innerScope = Object.assign({}, scopeValue, { it: item });
        return Boolean(evaluateExpression2(condition, innerScope, 0));
      });
      if (index2 !== -1) {
        current[index2] = value;
        entitiesChanged(current);
      }
      return;
    } else if (finalRawKey.startsWith("[") && finalRawKey.endsWith("]")) {
      const innerExpr = finalRawKey.slice(1, -1);
      const lookup = evaluateExpression2(innerExpr, scopeValue, 0);
      const finalKey = Array.isArray(current) ? Number(lookup) : valueToString2(lookup);
      if (current && typeof current === "object" && "__type" in current && (finalKey === "id" || finalKey === "__type")) throw new Error(`Entity identity is immutable: ${finalKey}`);
      current[finalKey] = value;
      entitiesChanged(current);
      entityMoved(current);
    } else {
      current[finalRawKey] = value;
      if (["x", "y", "z", "visible", "scale"].includes(finalRawKey)) entityMoved(current);
    }
  }
  function deletePath(pathExpr, locals) {
    const segments = splitPathSegments2(pathExpr);
    if (!segments.length) return;
    const baseKey = segments[0];
    if (!ctx().logicState && moduleState(baseKey)) throw new Error(`Module state is read-only outside its actions: ${baseKey}`);
    let current;
    if (locals && Object.prototype.hasOwnProperty.call(locals, baseKey)) {
      current = locals[baseKey];
      if (segments.length === 1) {
        delete locals[baseKey];
        return;
      }
    } else {
      if (ctx().logicOwner?.startsWith("@") && (baseKey === "id" || baseKey === "__type")) {
        throw new Error(`Entity identity is immutable: ${baseKey}`);
      }
      current = (ctx().logicState ?? ctx().app.state)[baseKey];
      if (segments.length === 1) {
        delete (ctx().logicState ?? ctx().app.state)[baseKey];
        return;
      }
    }
    for (let i = 1; i < segments.length - 1; i += 1) {
      const segment = segments[i];
      const scopeValue2 = buildScope(locals);
      if (Array.isArray(current) && segment.startsWith("[].(") && segment.endsWith(")")) {
        const condition = segment.slice(4, -1);
        const match = current.find((item) => {
          const innerScope = Object.assign({}, scopeValue2, { it: item });
          return Boolean(evaluateExpression2(condition, innerScope, 0));
        });
        if (match !== void 0) {
          current = match;
          continue;
        } else return;
      } else if (segment.startsWith("[") && segment.endsWith("]")) {
        const innerExpr = segment.slice(1, -1);
        const lookup = evaluateExpression2(innerExpr, scopeValue2, 0);
        const key2 = Array.isArray(current) ? Number(lookup) : valueToString2(lookup);
        if (current[key2] === void 0) return;
        current = current[key2];
      } else {
        const key2 = segment;
        if (current[key2] === void 0) return;
        current = current[key2];
      }
    }
    const finalRawKey = segments[segments.length - 1];
    if (current && typeof current === "object" && "__type" in current && (finalRawKey === "id" || finalRawKey === "__type")) throw new Error(`Entity identity is immutable: ${finalRawKey}`);
    const scopeValue = buildScope(locals);
    if (Array.isArray(current) && finalRawKey.startsWith("[].(") && finalRawKey.endsWith(")")) {
      const condition = finalRawKey.slice(4, -1);
      const index2 = current.findIndex((item) => {
        const innerScope = Object.assign({}, scopeValue, { it: item });
        return Boolean(evaluateExpression2(condition, innerScope, 0));
      });
      if (index2 !== -1) {
        current.splice(index2, 1);
        entitiesChanged(current);
      }
    } else if (finalRawKey.startsWith("[") && finalRawKey.endsWith("]")) {
      const innerExpr = finalRawKey.slice(1, -1);
      const lookup = evaluateExpression2(innerExpr, scopeValue, 0);
      const finalKey = Array.isArray(current) ? Number(lookup) : valueToString2(lookup);
      if (current && typeof current === "object" && "__type" in current && (finalKey === "id" || finalKey === "__type")) throw new Error(`Entity identity is immutable: ${finalKey}`);
      if (Array.isArray(current) && typeof finalKey === "number") {
        current.splice(finalKey, 1);
        entitiesChanged(current);
      } else {
        delete current[finalKey];
      }
    } else {
      if (Array.isArray(current) && !isNaN(Number(finalRawKey))) {
        current.splice(Number(finalRawKey), 1);
      } else {
        delete current[finalRawKey];
      }
    }
    entitiesChanged(current);
    entityMoved(current);
  }
  function executeStatement(statement, locals) {
    const trimmed = String(statement || "").trim();
    if (!trimmed) return true;
    const mesh2 = /^staticmesh\.(invite|join|accept|send|close)(?:\s+(.+))?$/.exec(trimmed);
    if (mesh2) {
      const operation = mesh2[1];
      const argument = mesh2[2];
      if ((operation === "invite" || operation === "close") && argument || (operation === "send" || operation === "accept") && !argument) {
        throw new Error(`Invalid arguments for staticmesh.${operation}`);
      }
      const command = ctx().staticMesh;
      if (!command) throw new Error("This page does not declare static_mesh.");
      command(operation, argument ? evaluateExpression2(argument, buildScope(locals, trimmed)) : void 0);
      return true;
    }
    if (storageAssignment(trimmed)) throw new Error("Storage I/O must be a top-level action step");
    if (parseFetchAssignment(trimmed)) {
      throw new Error(`'${trimmed}' is only supported as a top-level action step`);
    }
    if (trimmed.startsWith("call ")) {
      const rest = trimmed.slice(5).trim();
      const match = rest.match(/^([a-zA-Z_][\w]*(?:\.[a-zA-Z_][\w]*)*)(?:\s+(.*))?$/);
      if (!match) {
        throw new Error(`Unknown Rune-Web action: ${rest}`);
      }
      if (!match[1].includes(".") && !Object.prototype.hasOwnProperty.call(ctx().actionDefinitions, callableName(match[1], "action"))) {
        throw new Error(`Unknown Rune-Web action: ${rest}`);
      }
      const args = match[2] ? splitTopLevel2(match[2], ",").map((arg) => evaluateExpression2(arg, buildScope(locals, trimmed))) : [];
      ctx().app.invokeAction(match[1], args, locals);
      return true;
    }
    if (browserAction(trimmed, locals)) return true;
    if (trimmed.startsWith("sound ") || trimmed.startsWith("sound.") || trimmed.startsWith("play_sound(")) {
      let soundName = "";
      let argVal = void 0;
      if (trimmed.startsWith("sound.play(") && trimmed.endsWith(")")) {
        const inner = trimmed.slice(11, -1);
        const parts = splitTopLevel2(inner, ",");
        soundName = String(evaluateExpression2(parts[0], buildScope(locals, trimmed)) || "");
        if (parts.length > 1) {
          argVal = evaluateExpression2(parts[1], buildScope(locals, trimmed));
        }
      } else if (trimmed.startsWith("play_sound(") && trimmed.endsWith(")")) {
        const inner = trimmed.slice(11, -1);
        const parts = splitTopLevel2(inner, ",");
        soundName = String(evaluateExpression2(parts[0], buildScope(locals, trimmed)) || "");
        if (parts.length > 1) {
          argVal = evaluateExpression2(parts[1], buildScope(locals, trimmed));
        }
      } else if (trimmed.startsWith("sound.play ")) {
        soundName = String(evaluateExpression2(trimmed.slice(11), buildScope(locals, trimmed)) || "");
      } else if (trimmed.startsWith("sound.")) {
        soundName = trimmed.slice(6).trim();
      } else {
        soundName = String(evaluateExpression2(trimmed.slice(6), buildScope(locals, trimmed)) || "");
      }
      soundName = normalizeLiteral2(soundName);
      playSound(soundName, argVal);
      return true;
    }
    if (trimmed.startsWith("music ") || trimmed.startsWith("music.") || trimmed.startsWith("play_music(")) {
      if (trimmed === "music.stop" || trimmed === "music.stop()" || trimmed === "stop_music()") {
        stopMusic();
        return true;
      }
      if (trimmed === "music.pause" || trimmed === "music.pause()" || trimmed === "pause_music()") {
        pauseMusic();
        return true;
      }
      if (trimmed === "music.resume" || trimmed === "music.resume()" || trimmed === "resume_music()") {
        resumeMusic();
        return true;
      }
      if (/^music\.tempo\s*=/.test(trimmed)) {
        const expr = trimmed.slice(trimmed.indexOf("=") + 1).trim();
        const val = Number(evaluateExpression2(expr, buildScope(locals, trimmed)));
        if (!isNaN(val)) setMusicTempo(val);
        return true;
      }
      if (trimmed.startsWith("music.volume =") || trimmed.startsWith("music.volume=")) {
        const expr = trimmed.slice(trimmed.indexOf("=") + 1).trim();
        const val = Number(evaluateExpression2(expr, buildScope(locals, trimmed)));
        if (!isNaN(val)) setMusicVolume(val);
        return true;
      }
      if (trimmed.startsWith("music.effects(") && trimmed.endsWith(")")) {
        const scope = buildScope(locals, trimmed);
        const [track, master, sends] = splitTopLevel2(trimmed.slice("music.effects(".length, -1), ",").map((arg) => evaluateExpression2(arg, scope));
        setMusicEffects(track, master, sends);
        return true;
      }
      if (trimmed.startsWith("music.mute(") && trimmed.endsWith(")")) {
        const scope = buildScope(locals, trimmed);
        const [channel, muted] = splitTopLevel2(trimmed.slice("music.mute(".length, -1), ",").map((arg) => evaluateExpression2(arg, scope));
        setTrackMute(String(channel), muted === true);
        return true;
      }
      if (trimmed.startsWith("music.instrument(") && trimmed.endsWith(")")) {
        const scope = buildScope(locals, trimmed);
        const [channel, instrument, voice] = splitTopLevel2(trimmed.slice("music.instrument(".length, -1), ",").map((arg) => evaluateExpression2(arg, scope));
        setTrackInstrument(String(channel), String(instrument), voice);
        return true;
      }
      if (trimmed.startsWith("music.audition(") && trimmed.endsWith(")")) {
        const scope = buildScope(locals, trimmed);
        const [note, instrument, voice, bpm] = splitTopLevel2(trimmed.slice("music.audition(".length, -1), ",").map((arg) => evaluateExpression2(arg, scope));
        auditionMusicNote(String(note), String(instrument), voice, typeof bpm === "number" && Number.isFinite(bpm) && bpm > 0 ? bpm : void 0);
        return true;
      }
      if (trimmed.startsWith("music.compose(") || trimmed.startsWith("music.register(")) {
        const inner = trimmed.slice(trimmed.indexOf("(") + 1, -1);
        const parts = splitTopLevel2(inner, ",");
        if (parts.length >= 4) {
          const name2 = String(evaluateExpression2(parts[0], buildScope(locals, trimmed)));
          const tempo = Number(evaluateExpression2(parts[1], buildScope(locals, trimmed))) || 128;
          const lead = String(evaluateExpression2(parts[2], buildScope(locals, trimmed)));
          const bass = String(evaluateExpression2(parts[3], buildScope(locals, trimmed)));
          const drums = parts.length > 4 ? String(evaluateExpression2(parts[4], buildScope(locals, trimmed))) : "";
          const timeSig = parts.length > 5 ? String(evaluateExpression2(parts[5], buildScope(locals, trimmed))) : "4/4";
          const state = ctx().app.state;
          const songBars = Number(state.bars) || 4;
          registerMusic({
            [name2]: {
              music_type: "8bit",
              tempo,
              time_signature: timeSig,
              bars: songBars,
              loop_track: true,
              volume: 0.2,
              lead,
              bass,
              drums
            }
          });
        }
        return true;
      }
      if (trimmed.startsWith("music.compose_song(") || trimmed.startsWith("music.register_song(")) {
        const inner = trimmed.slice(trimmed.indexOf("(") + 1, -1);
        const parts = splitTopLevel2(inner, ",");
        if (parts.length >= 2) {
          const name2 = String(evaluateExpression2(parts[0], buildScope(locals, trimmed)));
          const songConfig = evaluateExpression2(parts[1], buildScope(locals, trimmed));
          if (songConfig && typeof songConfig === "object") {
            registerMusic({
              [name2]: songConfig
            });
          }
        }
        return true;
      }
      if (trimmed === "music.play" || trimmed === "music.play()" || trimmed.startsWith("music.play(") || trimmed.startsWith("music.play ") || trimmed.startsWith("play_music(") || trimmed.startsWith("music ") && !trimmed.startsWith("music.tempo") && !trimmed.startsWith("music.volume")) {
        let trackName = "";
        let startBeat;
        let fadeSeconds;
        if ((trimmed.startsWith("music.play(") || trimmed.startsWith("play_music(")) && trimmed.endsWith(")")) {
          const [name2, beat, fade] = splitTopLevel2(trimmed.slice(trimmed.indexOf("(") + 1, -1), ",");
          const scope = buildScope(locals, trimmed);
          trackName = String(evaluateExpression2(name2, scope) || "");
          if (beat !== void 0) startBeat = Number(evaluateExpression2(beat, scope));
          if (fade !== void 0) fadeSeconds = Number(evaluateExpression2(fade, scope));
        } else if (trimmed.startsWith("music.play ")) {
          trackName = String(evaluateExpression2(trimmed.slice(11), buildScope(locals, trimmed)) || "");
        } else if (trimmed.startsWith("music ")) {
          trackName = String(evaluateExpression2(trimmed.slice(6), buildScope(locals, trimmed)) || "");
        }
        trackName = normalizeLiteral2(trackName);
        if (trackName) {
          if (fadeSeconds !== void 0) playMusic(trackName, startBeat, fadeSeconds);
          else if (startBeat === void 0) playMusic(trackName);
          else playMusic(trackName, startBeat);
        }
        return true;
      }
    }
    if (trimmed === "music.sync_steps" || trimmed === "music.sync_steps()") {
      const state = ctx().app?.state;
      if (state) {
        syncSequencerState(state);
        if (typeof ctx().app.render === "function") {
          ctx().app.render();
        }
      }
      return true;
    }
    if (trimmed.startsWith("music.select_step(") && trimmed.endsWith(")")) {
      const inner = trimmed.slice(18, -1);
      const id = Number(evaluateExpression2(inner, buildScope(locals, trimmed)));
      const state = ctx().app?.state;
      if (state) {
        state.selected_step_id = id;
        const voice = String(state.active_voice || "lead");
        syncSequencerState(state);
        const step = state.active_steps.find((s) => s.id === id);
        if (step && !step.is_bar && !step.is_rest) {
          state.selected_note = step.note;
          if (step.is_chord && step.chord_notes && step.chord_notes.length > 0) {
            for (const cn of step.chord_notes) {
              if (voice === "drums" || ["kick", "snare", "hihat"].includes(cn)) {
                playSound("drum_" + cn);
              } else if (voice === "bass") {
                playSound("key_bass");
              } else {
                playSound("key_lead");
              }
            }
          } else {
            if (voice === "drums") {
              playSound("drum_" + step.note);
            } else if (voice === "bass") {
              playSound("key_bass");
            } else {
              playSound("key_lead");
            }
          }
        }
        if (typeof ctx().app.render === "function") {
          ctx().app.render();
        }
      }
      return true;
    }
    function syncMusicState(state) {
      if (!state || !state.selected_song) return;
      const name2 = String(state.selected_song);
      const tempo = Number(state.tempo) || 128;
      const timeSig = String(state.time_signature || "4/4");
      const bars = Number(state.bars) || 4;
      const lead = String(state.lead_track || "");
      const bass = String(state.bass_track || "");
      const drums = String(state.drums_track || "");
      registerMusic({
        [name2]: {
          music_type: "8bit",
          tempo,
          time_signature: timeSig,
          bars,
          loop_track: true,
          volume: 0.2,
          lead,
          bass,
          drums
        }
      });
    }
    if (trimmed.startsWith("music.delete_step(") && trimmed.endsWith(")")) {
      const inner = trimmed.slice(18, -1);
      const id = Number(evaluateExpression2(inner, buildScope(locals, trimmed)));
      const state = ctx().app?.state;
      if (state) {
        const voice = String(state.active_voice || "lead");
        const score = String(state[voice + "_track"] || "");
        const timeSig = String(state.time_signature || "4/4");
        const selectedBar = Number(state.selected_bar ?? 0);
        const tokens2 = score.trim().split(/\s+/).filter(Boolean);
        if (id >= 0 && id < tokens2.length) {
          tokens2.splice(id, 1);
          state[voice + "_track"] = tokens2.join(" ");
          state.selected_step_id = -1;
          state.active_steps = parseTrackToSteps(state[voice + "_track"], -1, timeSig, selectedBar);
          syncMusicState(state);
          if (typeof ctx().app.render === "function") {
            ctx().app.render();
          }
        }
      }
      return true;
    }
    if (trimmed.startsWith("music.stretch_step(") && trimmed.endsWith(")")) {
      const inner = trimmed.slice(19, -1);
      const parts = splitTopLevel2(inner, ",");
      const id = Number(evaluateExpression2(parts[0], buildScope(locals, trimmed)));
      const delta = parts.length > 1 ? Number(evaluateExpression2(parts[1], buildScope(locals, trimmed))) : 1;
      const state = ctx().app?.state;
      if (state) {
        const voice = String(state.active_voice || "lead");
        const score = String(state[voice + "_track"] || "");
        const timeSig = String(state.time_signature || "4/4");
        const selectedBar = Number(state.selected_bar ?? 0);
        const tokens2 = score.trim().split(/\s+/).filter(Boolean);
        if (id >= 0 && id < tokens2.length) {
          const raw = tokens2[id];
          if (raw !== "|") {
            const DURS = [":16", ":8", ":4", ":2", ":1"];
            let currentDur = ":8";
            let prefix = raw;
            if (raw.startsWith("[") && raw.includes("]")) {
              const closeIdx = raw.indexOf("]");
              prefix = raw.slice(0, closeIdx + 1);
              currentDur = raw.slice(closeIdx + 1) || ":8";
            } else {
              const colonIdx = raw.indexOf(":");
              prefix = colonIdx !== -1 ? raw.slice(0, colonIdx) : raw;
              currentDur = colonIdx !== -1 ? raw.slice(colonIdx) : ":8";
            }
            let durIdx = DURS.indexOf(currentDur);
            if (durIdx === -1) durIdx = 1;
            const newDurIdx = Math.max(0, Math.min(DURS.length - 1, durIdx + delta));
            tokens2[id] = `${prefix}${DURS[newDurIdx]}`;
            state[voice + "_track"] = tokens2.join(" ");
            state.active_steps = parseTrackToSteps(state[voice + "_track"], id, timeSig, selectedBar);
            syncMusicState(state);
            if (typeof ctx().app.render === "function") {
              ctx().app.render();
            }
          }
        }
      }
      return true;
    }
    if (trimmed.startsWith("music.stack_chord_note(") && trimmed.endsWith(")")) {
      const inner = trimmed.slice(23, -1);
      const parts = splitTopLevel2(inner, ",");
      const note = String(evaluateExpression2(parts[0], buildScope(locals, trimmed)));
      const dur = parts[1] ? String(evaluateExpression2(parts[1], buildScope(locals, trimmed))) : ":8";
      const state = ctx().app?.state;
      if (state) {
        const voice = String(state.active_voice || "lead");
        const score = String(state[voice + "_track"] || "").trim();
        const timeSig = String(state.time_signature || "4/4");
        const selectedBar = Number(state.selected_bar ?? 0);
        const tokens2 = score.length > 0 ? score.split(/\s+/).filter(Boolean) : [];
        if (tokens2.length > 0) {
          const lastToken = tokens2[tokens2.length - 1];
          if (lastToken.startsWith("[") && lastToken.includes("]")) {
            const closeIdx = lastToken.indexOf("]");
            const currentNotes = lastToken.slice(1, closeIdx).split(/[,+]/).map((s) => s.trim()).filter(Boolean);
            const currentDur = lastToken.slice(closeIdx + 1) || dur;
            if (!currentNotes.includes(note)) {
              currentNotes.push(note);
              tokens2[tokens2.length - 1] = `[${currentNotes.join(",")}]${currentDur}`;
            }
          } else {
            tokens2.push(`[${note}]${dur}`);
          }
        } else {
          tokens2.push(`[${note}]${dur}`);
        }
        state[voice + "_track"] = tokens2.join(" ");
        state.selected_note = note;
        state.active_steps = parseTrackToSteps(state[voice + "_track"], tokens2.length - 1, timeSig, selectedBar);
        syncMusicState(state);
        if (typeof ctx().app.render === "function") {
          ctx().app.render();
        }
      }
      return true;
    }
    if (trimmed === "music.add_bar" || trimmed === "music.add_bar()") {
      const state = ctx().app?.state;
      if (state) {
        const voice = String(state.active_voice || "lead");
        const score = String(state[voice + "_track"] || "").trim();
        const timeSig = String(state.time_signature || "4/4");
        const selectedBar = Number(state.selected_bar ?? 0);
        state[voice + "_track"] = score.length > 0 ? `${score} |` : "|";
        state.active_steps = parseTrackToSteps(state[voice + "_track"], -1, timeSig, selectedBar);
        syncMusicState(state);
        if (typeof ctx().app.render === "function") {
          ctx().app.render();
        }
      }
      return true;
    }
    if (trimmed.startsWith("music.duplicate_bar(") && trimmed.endsWith(")")) {
      const inner = trimmed.slice(20, -1);
      const barNum = Number(evaluateExpression2(inner, buildScope(locals, trimmed))) || 1;
      const state = ctx().app?.state;
      if (state) {
        const voice = String(state.active_voice || "lead");
        const score = String(state[voice + "_track"] || "").trim();
        const timeSig = String(state.time_signature || "4/4");
        const selectedBar = Number(state.selected_bar ?? 0);
        const bars = score.split("|").map((b) => b.trim());
        const barIdx = Math.max(0, Math.min(bars.length - 1, barNum - 1));
        if (bars[barIdx] !== void 0) {
          bars.push(bars[barIdx]);
          state[voice + "_track"] = bars.join(" | ");
          state.active_steps = parseTrackToSteps(state[voice + "_track"], -1, timeSig, selectedBar);
          syncMusicState(state);
          if (typeof ctx().app.render === "function") {
            ctx().app.render();
          }
        }
      }
      return true;
    }
    if (trimmed.startsWith("music.delete_bar(") && trimmed.endsWith(")")) {
      const inner = trimmed.slice(17, -1);
      const barNum = Number(evaluateExpression2(inner, buildScope(locals, trimmed))) || 1;
      const state = ctx().app?.state;
      if (state) {
        const voice = String(state.active_voice || "lead");
        const score = String(state[voice + "_track"] || "").trim();
        const timeSig = String(state.time_signature || "4/4");
        const selectedBar = Number(state.selected_bar ?? 0);
        const bars = score.split("|").map((b) => b.trim());
        const barIdx = Math.max(0, Math.min(bars.length - 1, barNum - 1));
        if (bars.length > 1 && bars[barIdx] !== void 0) {
          bars.splice(barIdx, 1);
          state[voice + "_track"] = bars.join(" | ");
          state.active_steps = parseTrackToSteps(state[voice + "_track"], -1, timeSig, selectedBar);
          syncMusicState(state);
          if (typeof ctx().app.render === "function") {
            ctx().app.render();
          }
        }
      }
      return true;
    }
    if (trimmed.startsWith("pixel3d.draw(") && trimmed.endsWith(")")) {
      const scope = buildScope(locals, trimmed);
      const parts = splitTopLevel2(trimmed.slice("pixel3d.draw(".length, -1), ",");
      if (parts.length >= 2) {
        const viewId = String(evaluateExpression2(parts[0], scope) ?? "main");
        const scene = evaluateExpression2(parts[1], scope);
        drawPixel3DView(viewId, scene);
      }
      return true;
    }
    if (trimmed.startsWith("storage.set(") || trimmed.startsWith("storage.save(") || trimmed.startsWith("local_storage.set(") || trimmed.startsWith("localStorage.set(")) {
      const inner = trimmed.slice(trimmed.indexOf("(") + 1, -1);
      const parts = splitTopLevel2(inner, ",");
      if (parts.length >= 2) {
        const key2 = String(evaluateExpression2(parts[0], buildScope(locals, trimmed)));
        const val = evaluateExpression2(parts[1], buildScope(locals, trimmed));
        const serialized = typeof val === "string" ? val : JSON.stringify(val);
        setStorageItem(key2, serialized);
      }
      return true;
    }
    if (trimmed.startsWith("storage.set ") || trimmed.startsWith("storage.save ")) {
      const rest = trimmed.slice(12).trim();
      const parts = splitTopLevel2(rest, ",");
      if (parts.length >= 2) {
        const key2 = String(evaluateExpression2(parts[0], buildScope(locals, trimmed)));
        const val = evaluateExpression2(parts[1], buildScope(locals, trimmed));
        const serialized = typeof val === "string" ? val : JSON.stringify(val);
        setStorageItem(key2, serialized);
      }
      return true;
    }
    if (trimmed.startsWith("storage.remove(") || trimmed.startsWith("storage.delete(") || trimmed.startsWith("local_storage.remove(")) {
      const inner = trimmed.slice(trimmed.indexOf("(") + 1, -1);
      const key2 = String(evaluateExpression2(inner, buildScope(locals, trimmed)));
      removeStorageItem(key2);
      return true;
    }
    if (trimmed === "storage.clear()" || trimmed === "storage.clear" || trimmed === "local_storage.clear()") {
      clearStorage();
      return true;
    }
    const loadPrefix = trimmed.startsWith("partition.load(") && trimmed.endsWith(")") ? "partition.load(" : trimmed.startsWith("partial.load(") && trimmed.endsWith(")") ? "partial.load(" : trimmed.startsWith("partition.load ") ? "partition.load " : trimmed.startsWith("partial.load ") ? "partial.load " : null;
    if (loadPrefix) {
      const inner = loadPrefix.endsWith("(") ? trimmed.slice(loadPrefix.length, -1) : trimmed.slice(loadPrefix.length);
      const parts = splitTopLevel2(inner, ",").map((p) => p.trim()).filter(Boolean);
      if (parts.length >= 1) {
        const scope = buildScope(locals, trimmed);
        const name2 = String(evaluateExpression2(parts[0], scope));
        const resolveCallbackName = (expr) => {
          if (!expr) return void 0;
          const val = evaluateExpression2(expr, scope);
          if (typeof val === "string" && val.trim()) return val.trim();
          if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(expr)) return expr;
          return void 0;
        };
        const onReady = resolveCallbackName(parts[1]);
        const onError = resolveCallbackName(parts[2]);
        partitionManager().load(name2, onReady, onError);
      }
      return true;
    }
    const unloadPrefix = trimmed.startsWith("partition.unload(") && trimmed.endsWith(")") ? "partition.unload(" : trimmed.startsWith("partial.unload(") && trimmed.endsWith(")") ? "partial.unload(" : trimmed.startsWith("partition.unload ") ? "partition.unload " : trimmed.startsWith("partial.unload ") ? "partial.unload " : null;
    if (unloadPrefix) {
      const inner = unloadPrefix.endsWith("(") ? trimmed.slice(unloadPrefix.length, -1) : trimmed.slice(unloadPrefix.length);
      const name2 = String(evaluateExpression2(inner.trim(), buildScope(locals, trimmed)));
      partitionManager().unload(name2);
      return true;
    }
    if (trimmed.startsWith("download(") && trimmed.endsWith(")")) {
      const inner = trimmed.slice(9, -1);
      const parts = splitTopLevel2(inner, ",");
      if (parts.length >= 2) {
        const filename = String(evaluateExpression2(parts[0], buildScope(locals, trimmed)));
        const content = String(evaluateExpression2(parts[1], buildScope(locals, trimmed)));
        downloadText(filename, content);
      }
      return true;
    }
    if (trimmed.startsWith("download ")) {
      const rest = trimmed.slice(9).trim();
      const parts = splitTopLevel2(rest, ",");
      if (parts.length >= 2) {
        const filename = String(evaluateExpression2(parts[0], buildScope(locals, trimmed)));
        const content = String(evaluateExpression2(parts[1], buildScope(locals, trimmed)));
        downloadText(filename, content);
      }
      return true;
    }
    if ((trimmed.startsWith("clipboard.copy(") || trimmed.startsWith("copy(")) && trimmed.endsWith(")")) {
      const inner = trimmed.slice(trimmed.indexOf("(") + 1, -1);
      const text = String(evaluateExpression2(inner, buildScope(locals, trimmed)));
      copyText(text);
      return true;
    }
    if (trimmed === "fullscreen.toggle()" || trimmed === "fullscreen.toggle" || trimmed === "fullscreen()" || trimmed === "fullscreen" || trimmed === "toggle_fullscreen()" || trimmed === "fullscreen.enter()" || trimmed === "fullscreen.exit()") {
      if (typeof document !== "undefined") {
        const doc = document;
        const docEl = document.documentElement;
        const isFs = Boolean(
          doc.fullscreenElement || doc.webkitFullscreenElement || doc.mozFullScreenElement || doc.msFullscreenElement || doc.body.getAttribute("data-fullscreen") === "true" || doc.body.classList.contains("fullscreen")
        );
        const shouldEnter = trimmed === "fullscreen.enter()" ? true : trimmed === "fullscreen.exit()" ? false : !isFs;
        if (shouldEnter) {
          if (docEl.requestFullscreen) {
            docEl.requestFullscreen().catch(() => {
            });
          } else if (docEl.webkitRequestFullscreen) {
            docEl.webkitRequestFullscreen();
          } else if (docEl.msRequestFullscreen) {
            docEl.msRequestFullscreen();
          }
          doc.body.setAttribute("data-fullscreen", "true");
          doc.body.classList.add("fullscreen");
        } else {
          if (doc.exitFullscreen) {
            doc.exitFullscreen().catch(() => {
            });
          } else if (doc.webkitExitFullscreen) {
            doc.webkitExitFullscreen();
          } else if (doc.msExitFullscreen) {
            doc.msExitFullscreen();
          }
          doc.body.removeAttribute("data-fullscreen");
          doc.body.classList.remove("fullscreen");
        }
        if (typeof window !== "undefined" && window.parent && window.parent !== window) {
          try {
            window.parent.postMessage({ type: "toggle_fullscreen", is_fullscreen: shouldEnter }, "*");
          } catch (_) {
          }
        }
        const app = ctx().app;
        if (typeof app?.state !== "undefined") {
          app.state.is_fullscreen = shouldEnter;
          if (typeof app.render === "function") {
            app.render();
          }
        }
      }
      return true;
    }
    const emitterMatch = trimmed.match(/^([A-Za-z_][\w]*)\.(burst|step)\((.*)\)$/);
    if (emitterMatch && ctx().emitters && Object.prototype.hasOwnProperty.call(ctx().emitters, emitterMatch[1])) {
      const name2 = emitterMatch[1];
      const method = emitterMatch[2];
      const cfg = ctx().emitters[name2] || {};
      const scope = buildScope(locals, trimmed);
      const existing = evaluateExpression2(name2, scope);
      const current = Array.isArray(existing) ? existing : [];
      if (method === "step") {
        if (current.length === 0) return true;
        const friction = cfg.friction ?? 0.92;
        const gravity = cfg.gravity ?? 0;
        const surviving = [];
        const rawCurrent2 = current.__raw || current;
        for (let i = 0; i < rawCurrent2.length; i += 1) {
          const item = rawCurrent2[i];
          if (!item || typeof item !== "object") continue;
          const p = item.__raw || item;
          const life2 = Number(p.life || 0) - 1;
          if (life2 <= 0) continue;
          const vx = Number(p.vx || 0) * friction;
          const vy = Number(p.vy || 0) * friction + gravity;
          p.x = Math.round((Number(p.x || 0) + Number(p.vx || 0)) * 10) / 10;
          p.y = Math.round((Number(p.y || 0) + Number(p.vy || 0)) * 10) / 10;
          p.vx = vx;
          p.vy = vy;
          p.life = life2;
          surviving.push(p);
        }
        assignPath2(name2, surviving, locals);
        return true;
      }
      const parts = emitterMatch[3].trim() ? splitTopLevel2(emitterMatch[3], ",") : [];
      if (parts.length < 2) {
        console.warn(`[rune-web] ${name2}.burst(x, y, [count, color, speed]) needs at least x and y`);
        return true;
      }
      const arg = (i) => parts.length > i ? evaluateExpression2(parts[i], scope) : void 0;
      const xVal = Math.round(Number(arg(0) || 0) * 10) / 10;
      const yVal = Math.round(Number(arg(1) || 0) * 10) / 10;
      const countVal = Number(arg(2) ?? cfg.count ?? 8);
      const colorVal = arg(3) !== void 0 ? valueToString2(arg(3)) : cfg.color ?? "#ffffff";
      const speedVal = Number(arg(4) ?? cfg.speed ?? 7);
      const life = cfg.life ?? 14;
      const maxParticles = cfg.max !== void 0 ? Number(cfg.max) : 36;
      const [minSize, maxSize] = Array.isArray(cfg.size) ? cfg.size : [cfg.size ?? 3, cfg.size ?? 5];
      const rawCurrent = current.__raw || current;
      const newParticles = [];
      for (let i = 0; i < countVal; i += 1) {
        const angle = Math.random() * Math.PI * 2;
        const velocity = (Math.random() * 0.7 + 0.3) * speedVal;
        newParticles.push({
          x: xVal,
          y: yVal,
          vx: Math.cos(angle) * velocity,
          vy: Math.sin(angle) * velocity,
          life,
          max_life: life,
          color: colorVal,
          size: minSize + Math.floor(Math.random() * (maxSize - minSize + 1))
        });
      }
      const combined = rawCurrent.concat(newParticles);
      const capped = combined.length > maxParticles ? combined.slice(combined.length - maxParticles) : combined;
      assignPath2(name2, capped, locals);
      return true;
    }
    const restoreMatch = trimmed.match(/^(?:restore|reset)\s+([a-zA-Z0-9_.[\]'"]+)$/) || trimmed.match(/^([a-zA-Z0-9_.[\]'"]+)\.(?:restore|reset)\(\)$/);
    if (restoreMatch) {
      const targetPath = restoreMatch[1].trim();
      const initial = ctx().initialState;
      if (initial && Object.prototype.hasOwnProperty.call(initial, targetPath)) {
        assignPath2(targetPath, JSON.parse(JSON.stringify(initial[targetPath])), locals);
        return true;
      }
      const targetVal = evaluateExpression2(targetPath, buildScope(locals, trimmed));
      if (Array.isArray(targetVal)) {
        for (const item of targetVal) {
          if (item && typeof item === "object") {
            for (const key2 of Object.keys(item)) {
              if (key2.startsWith("start_")) {
                const baseProp = key2.slice(6);
                item[baseProp] = item[key2];
              }
            }
            if ("alive" in item) {
              item.alive = true;
            }
          }
        }
        assignPath2(targetPath, targetVal, locals);
        return true;
      } else if (targetVal && typeof targetVal === "object") {
        const item = targetVal;
        for (const key2 of Object.keys(item)) {
          if (key2.startsWith("start_")) {
            item[key2.slice(6)] = item[key2];
          }
        }
        if ("alive" in item) {
          item.alive = true;
        }
        assignPath2(targetPath, item, locals);
        return true;
      }
      return true;
    }
    const compoundMatch = trimmed.match(/^([a-zA-Z0-9_.[\]'"]+)\s*(\+|\-|\*|\/)=\s*(.+)$/);
    if (compoundMatch) {
      const left = compoundMatch[1].trim();
      const op = compoundMatch[2];
      const right = compoundMatch[3].trim();
      const rightVal = evaluateExpression2(right, buildScope(locals, trimmed));
      const leftVal = evaluateExpression2(left, buildScope(locals, trimmed));
      let newVal;
      if (op === "+") {
        if (typeof leftVal === "number" && typeof rightVal === "number") {
          newVal = leftVal + rightVal;
        } else {
          newVal = `${valueToString2(leftVal)}${valueToString2(rightVal)}`;
        }
      } else if (op === "-") {
        newVal = Number(leftVal) - Number(rightVal);
      } else if (op === "*") {
        newVal = Number(leftVal) * Number(rightVal);
      } else if (op === "/") {
        newVal = Number(leftVal) / Number(rightVal);
      }
      assignPath2(left, newVal, locals);
      return true;
    }
    const historyStmt = trimmed.match(/^history\.(checkpoint|push|undo|redo|clear)(?:\(([\s\S]*)\)|\s+([\s\S]*))?$/);
    if (historyStmt) {
      const context = ctx();
      const hist = context.history;
      if (!hist) return true;
      const cmd = historyStmt[1];
      const rawArgs = (historyStmt[2] ?? historyStmt[3] ?? "").trim();
      const evalArgs = rawArgs ? splitTopLevel2(rawArgs, ",").map((a) => evaluateExpression2(a.trim(), buildScope(locals, trimmed))) : [];
      if (cmd === "checkpoint") {
        const keys2 = Array.isArray(evalArgs[0]) ? evalArgs[0].map(String) : [];
        const maxCap = evalArgs[1] !== void 0 ? Number(evalArgs[1]) : 50;
        hist.checkpoint(context.app.state, keys2, maxCap);
      } else if (cmd === "push") {
        const arg = evalArgs[0];
        const maxCap = evalArgs[1] !== void 0 ? Number(evalArgs[1]) : 50;
        if (Array.isArray(arg)) {
          hist.checkpoint(context.app.state, arg.map(String), maxCap);
        } else if (arg && typeof arg === "object" && "keys" in arg) {
          hist.pushEntry(arg, maxCap);
        }
      } else if (cmd === "undo") {
        hist.undo(context.app.state);
      } else if (cmd === "redo") {
        hist.redo(context.app.state);
      } else if (cmd === "clear") {
        hist.clear();
      }
      context.stateVersion = (context.stateVersion || 0) + 1;
      return true;
    }
    if (/^music\.tempo\s*=/.test(trimmed)) {
      handleBuiltin(trimmed, locals);
      return true;
    }
    if (trimmed.includes("=") && !trimmed.match(/^.+?\.push\(/)) {
      const assignmentMatch = trimmed.match(/^(.*?)(?<![!<>=])=(?!=)([\s\S]*)$/);
      if (assignmentMatch) {
        const rawLeft = assignmentMatch[1].trim();
        const left = rawLeft.replace(/^(?:local|let)\s+/, "");
        const right = assignmentMatch[2].trim();
        const histRhs = right.match(/^history\.(capture|undo|redo)\(([\s\S]*)\)$/);
        if (histRhs && ctx().history) {
          const hist = ctx().history;
          const fn = histRhs[1];
          const rawA = histRhs[2].trim();
          const aVals = rawA ? splitTopLevel2(rawA, ",").map((a) => evaluateExpression2(a.trim(), buildScope(locals, trimmed))) : [];
          let result = null;
          if (fn === "capture") {
            const keys2 = Array.isArray(aVals[0]) ? aVals[0].map(String) : [];
            result = hist.captureOnly(ctx().app.state, keys2);
          } else if (fn === "undo") {
            result = hist.undo(ctx().app.state);
          } else if (fn === "redo") {
            result = hist.redo(ctx().app.state);
          }
          if (left !== rawLeft) locals[left] = result;
          else assignPath2(left, result, locals);
          return true;
        }
        const builtinVal = handleBuiltin(right, locals);
        if (builtinVal == STOP) {
          return false;
        }
        if (builtinVal == NO_ACTION) {
          return true;
        }
        const value = builtinVal !== void 0 ? builtinVal : evaluateExpression2(right, buildScope(locals, trimmed));
        if (left !== rawLeft) {
          if (Array.isArray(value)) ctx().guppieLocalArrays?.add(value);
          trackGuppieModelArray(left, value);
          locals[left] = value;
        } else {
          if (Object.prototype.hasOwnProperty.call(locals, left) && Array.isArray(value)) {
            ctx().guppieLocalArrays?.add(value);
            trackGuppieModelArray(left, value);
          }
          assignPath2(left, value, locals);
        }
        return true;
      }
    }
    const cmdResult = handleBuiltin(trimmed, locals);
    if (cmdResult) {
      if (cmdResult == STOP) {
        return false;
      }
      return true;
    }
    const pushMatch = trimmed.match(/^(.+?)\.push\((.+)\)$/);
    if (pushMatch) {
      const path = pushMatch[1].trim();
      const arg = pushMatch[2].trim();
      const collection = evaluateExpression2(path, buildScope(locals, trimmed));
      if (Array.isArray(collection)) {
        const val = evaluateExpression2(arg, buildScope(locals, trimmed));
        if (ctx().guppieLocalArrays?.has(collection) && val !== null && typeof val === "object" && !Array.isArray(val) && collection.length >= 1024) {
          throw new GuppieCollectionError(`${path} exceeds capacity 1024`);
        }
        trackGuppieModelItem(collection, val);
        collection.push(val);
        assignPath2(path, collection, locals);
      }
      return true;
    }
    if (trimmed.includes("(") && trimmed.endsWith(")")) {
      const parenIndex = trimmed.indexOf("(");
      const funcName = trimmed.slice(0, parenIndex).trim();
      const argsStr = trimmed.slice(parenIndex + 1, -1);
      if (funcName === "window.__runeWebEmit") {
        const args = argsStr ? splitTopLevel2(argsStr, ",").map(
          (arg) => evaluateExpression2(arg, buildScope(locals, trimmed))
        ) : [];
        const emitFn = getWindowProp("__runeWebEmit");
        if (emitFn && typeof emitFn === "function") {
          emitFn.apply(null, args);
        }
        return true;
      }
    }
    return true;
  }
  function suspendForFetch(pending, locals, rest) {
    const context = ctx();
    runFetchAssignment(pending, locals).then(
      (value) => withContext(context, () => {
        try {
          assignPath2(pending.target, value, locals);
          executeSteps2(rest, locals);
        } catch (error) {
          console.error(error);
        }
        context.app.render();
      }),
      (error) => withContext(context, () => reportFetchFailure(error, pending.onError, locals))
    );
  }
  function executeHelperSteps(steps, locals) {
    const box = { returned: false, value: void 0 };
    executeSteps2(steps, locals, true, box);
    return box.value;
  }
  function executeSteps2(steps, locals, nested = false, returnBox, loopControl) {
    for (let i = 0; i < steps.length; i++) {
      const step = steps[i];
      if (Object.prototype.hasOwnProperty.call(step, "Statement")) {
        const stmt = String(step.Statement || "").trim();
        if (stmt === "continue") {
          if (!loopControl) throw new Error("continue requires a loop");
          loopControl.continued = true;
          return false;
        }
        if (returnBox && (stmt === "return" || stmt.startsWith("return "))) {
          returnBox.returned = true;
          returnBox.value = stmt === "return" ? void 0 : evaluateExpression2(stmt.slice(7).trim(), buildScope(locals, stmt));
          return false;
        }
        const storage = storageAssignment(step.Statement);
        if (storage) {
          if (nested) throw new Error("Storage I/O must be a top-level action step");
          const context = ctx();
          const packet = evaluateExpression2(storage.packet, buildScope(locals, step.Statement));
          requestDataSource(storage.source, packet, { kind: storage.kind }).then(
            (result) => withContext(context, () => {
              assignPath2(storage.target, result, locals);
              executeSteps2(steps.slice(i + 1), locals);
              context.app.render();
            }),
            (error) => withContext(context, () => {
              if (storage.onError) context.app.invokeAction(storage.onError, [{ message: String(error.message ?? error) }], locals);
              else console.error(error);
              context.app.render();
            })
          );
          return false;
        }
        const pending = parseFetchAssignment(step.Statement);
        if (pending) {
          if (nested) {
            throw new Error(`'${step.Statement}' must be a top-level action step, not inside if/for. Use 'fetch-json <url> then <action>' there.`);
          }
          suspendForFetch(pending, locals, steps.slice(i + 1));
          return false;
        }
        if (!executeStatement(step.Statement, locals)) return false;
        continue;
      }
      if (Object.prototype.hasOwnProperty.call(step, "Conditional")) {
        const conditional = step.Conditional;
        if (Boolean(
          evaluateExpression2(
            conditional.condition,
            buildScope(locals, conditional.condition)
          )
        )) {
          if (!executeSteps2(conditional.steps || [], locals, true, returnBox, loopControl)) return false;
        } else {
          let branchTaken = false;
          for (const branch of conditional.else_branches || []) {
            if (Boolean(evaluateExpression2(branch.condition, buildScope(locals, branch.condition)))) {
              branchTaken = true;
              if (!executeSteps2(branch.steps || [], locals, true, returnBox, loopControl)) return false;
              break;
            }
          }
          if (!branchTaken && conditional.else_steps && conditional.else_steps.length > 0) {
            if (!executeSteps2(conditional.else_steps, locals, true, returnBox, loopControl)) return false;
          }
        }
      }
      if (Object.prototype.hasOwnProperty.call(step, "Match")) {
        const matchStep = step.Match;
        const targetVal = evaluateExpression2(
          matchStep.expression,
          buildScope(locals, matchStep.expression)
        );
        for (const c of matchStep.cases) {
          const pat = c.pattern.trim();
          let matched = false;
          if (pat === "else" || pat === "_" || pat === "default" || pat === "*") {
            matched = true;
          } else {
            const parts = splitTopLevel2(pat, ",");
            for (const p of parts) {
              const trimmedP = p.trim();
              let caseVal;
              try {
                caseVal = evaluateExpression2(trimmedP, buildScope(locals, trimmedP));
              } catch {
                caseVal = trimmedP;
              }
              if (caseVal === targetVal || String(caseVal) === String(targetVal) || trimmedP === targetVal) {
                matched = true;
                break;
              }
            }
          }
          if (matched) {
            if (!executeSteps2(c.steps || [], locals, true, returnBox, loopControl)) return false;
            break;
          }
        }
      }
      if (Object.prototype.hasOwnProperty.call(step, "ForLoop")) {
        const loop = step.ForLoop;
        const collection = evaluateExpression2(
          loop.collection,
          buildScope(locals, loop.collection)
        );
        if (Array.isArray(collection)) {
          for (let i2 = 0; i2 < collection.length; i2++) {
            const item = collection[i2];
            const childLocals = Object.assign(
              {},
              locals || {}
            );
            childLocals[loop.item_name] = item;
            if (loop.index_name) {
              childLocals[loop.index_name] = i2;
            }
            const loopControl2 = { continued: false };
            const cont = executeSteps2(loop.steps || [], childLocals, true, returnBox, loopControl2);
            for (const key2 of Object.keys(locals)) {
              if (key2 !== loop.item_name && key2 !== loop.index_name) {
                locals[key2] = childLocals[key2];
              }
            }
            if (!cont) {
              if (returnBox?.returned) return false;
              if (loopControl2.continued) continue;
              break;
            }
          }
        }
      }
    }
    return true;
  }
  function storageAssignment(source) {
    const match = source.trim().match(/^([\w$.[\]'\"]+)\s*=\s*(db|events)\s+([A-Za-z_][\w-]*)\s+([\s\S]+?)(?:\s+catch\s+([\w]+))?$/);
    return match ? { target: match[1], kind: match[2], source: match[3], packet: match[4], onError: match[5] } : null;
  }
  var PITCH_ROWS = {
    "C5": 0,
    "B4": 1,
    "A#4": 2,
    "BB4": 2,
    "A4": 3,
    "G#4": 4,
    "AB4": 4,
    "G4": 5,
    "F#4": 6,
    "GB4": 6,
    "F4": 7,
    "E4": 8,
    "D#4": 9,
    "EB4": 9,
    "D4": 10,
    "C#4": 11,
    "DB4": 11,
    "C4": 12,
    "B3": 13,
    "A#3": 14,
    "BB3": 14,
    "A3": 15,
    "G#3": 16,
    "AB3": 16,
    "G3": 17,
    "F#3": 18,
    "GB3": 18,
    "F3": 19,
    "E3": 20,
    "D#3": 21,
    "EB3": 21,
    "D3": 22,
    "C#3": 23,
    "DB3": 23,
    "C3": 24,
    "B2": 25,
    "A#2": 26,
    "BB2": 26,
    "A2": 27,
    "G#2": 28,
    "AB2": 28,
    "G2": 29,
    "F#2": 30,
    "GB2": 30,
    "F2": 31,
    "E2": 32,
    "D2": 33,
    "C2": 34,
    "A1": 35,
    // Drums
    "hihat": 0,
    "snare": 1,
    "kick": 2
  };
  function getPitchRow(pitch, isDrum) {
    if (isDrum) {
      const p = pitch.toLowerCase();
      if (p.includes("hihat") || p.includes("crash")) return 0;
      if (p.includes("snare") || p.includes("tom")) return 1;
      return 2;
    }
    const clean = pitch.toUpperCase().trim();
    if (clean in PITCH_ROWS) return PITCH_ROWS[clean];
    const match = clean.match(/^([A-G][#B]?)([0-8])$/);
    if (match) {
      const oct = parseInt(match[2], 10);
      if (oct >= 5) return 0;
      if (oct === 4) return 8;
      if (oct === 3) return 15;
      if (oct <= 2) return 27;
    }
    return 12;
  }
  function parseTrackToSteps(scoreStr, selectedIdx, timeSignature = "4/4", selectedBar = 0) {
    if (!scoreStr) return [];
    const tokens2 = String(scoreStr).trim().split(/\s+/).filter(Boolean);
    const steps = [];
    const beatsPerBar = timeSignature.startsWith("3/") ? 3 : 4;
    let barNum = 1;
    let currentBeatInBar = 0;
    let totalBeatOffset = 0;
    let stepInBar = 1;
    for (let i = 0; i < tokens2.length; i++) {
      const raw = tokens2[i];
      if (raw === "|") {
        const totalLeft2 = Math.round(totalBeatOffset * 120);
        const barLeft2 = Math.round(currentBeatInBar * 120);
        steps.push({
          id: i,
          raw,
          note: "|",
          duration: "",
          len_label: "BAR " + barNum,
          beats: 0,
          is_bar: true,
          is_chord: false,
          is_rest: false,
          is_selected: i === selectedIdx,
          bar_num: barNum,
          step_num: stepInBar,
          pitch_class: "step-bar",
          matrix_top: 0,
          matrix_left: selectedBar > 0 ? barLeft2 : totalLeft2,
          matrix_total_left: totalLeft2,
          matrix_bar_left: barLeft2,
          matrix_width: 8,
          strip_width: 54,
          can_stretch: false,
          can_shorten: false
        });
        barNum += 1;
        currentBeatInBar = 0;
        stepInBar = 1;
        continue;
      }
      let pitch = raw;
      let dur = ":8";
      let isChord = false;
      let chordNotes = [];
      if (raw.startsWith("[") && raw.includes("]")) {
        const closeIdx = raw.indexOf("]");
        pitch = raw.slice(1, closeIdx);
        const after = raw.slice(closeIdx + 1);
        dur = after.startsWith(":") ? after : ":8";
        isChord = true;
        chordNotes = pitch.split(/[,+]/).map((s) => s.trim()).filter(Boolean);
      } else {
        const colonIdx = raw.indexOf(":");
        pitch = colonIdx !== -1 ? raw.slice(0, colonIdx) : raw;
        dur = colonIdx !== -1 ? raw.slice(colonIdx) : ":8";
        if (pitch.includes("+")) {
          isChord = true;
          chordNotes = pitch.split("+").map((s) => s.trim()).filter(Boolean);
        }
      }
      const isRest = pitch === "-" || pitch.toLowerCase() === "rest";
      let lenLabel = "1/8";
      let beats = 0.5;
      if (dur === ":16") {
        lenLabel = "1/16";
        beats = 0.25;
      } else if (dur === ":8") {
        lenLabel = "1/8";
        beats = 0.5;
      } else if (dur === ":4") {
        lenLabel = "1/4";
        beats = 1;
      } else if (dur === ":2") {
        lenLabel = "1/2";
        beats = 2;
      } else if (dur === ":1") {
        lenLabel = "1/1";
        beats = beatsPerBar;
      }
      let pitchClass = "step-note";
      if (isRest) pitchClass = "step-rest";
      else if (isChord) pitchClass = "step-chord";
      else if (pitch.includes("2") || pitch.includes("1")) pitchClass = "step-bass";
      else if (pitch.includes("3")) pitchClass = "step-mid-low";
      else if (pitch.includes("4")) pitchClass = "step-mid";
      else if (pitch.includes("5")) pitchClass = "step-high";
      else if (pitch === "kick") pitchClass = "step-kick";
      else if (pitch === "snare") pitchClass = "step-snare";
      else if (pitch === "hihat") pitchClass = "step-hihat";
      const rootPitch = isChord && chordNotes.length > 0 ? chordNotes[0] : pitch;
      const isDrumPitch = ["kick", "snare", "hihat", "crash", "tom"].includes(rootPitch.toLowerCase());
      const row = getPitchRow(rootPitch, isDrumPitch);
      const rowHeight = isDrumPitch ? 48 : 28;
      const matrixTop = row * rowHeight + 2;
      const totalLeft = Math.round(totalBeatOffset * 120);
      const barLeft = Math.round(currentBeatInBar * 120);
      const matrixLeft = selectedBar > 0 ? barLeft : totalLeft;
      const matrixWidth = Math.max(34, Math.round(beats * 120) - 4);
      const stripWidth = Math.max(54, Math.round(beats * 140));
      const displayNote = isRest ? "REST" : isChord ? pitch.startsWith("[") ? pitch : `[${pitch}]` : pitch;
      steps.push({
        id: i,
        raw,
        note: displayNote,
        chord_notes: isChord ? chordNotes : [pitch],
        duration: dur,
        len_label: lenLabel,
        beats,
        is_bar: false,
        is_chord: isChord,
        is_rest: isRest,
        is_selected: i === selectedIdx,
        bar_num: barNum,
        step_num: stepInBar,
        pitch_class: pitchClass,
        pitch_row: row,
        matrix_top: matrixTop,
        matrix_left: matrixLeft,
        matrix_total_left: totalLeft,
        matrix_bar_left: barLeft,
        matrix_width: matrixWidth,
        strip_width: stripWidth,
        can_stretch: beats < 4,
        can_shorten: beats > 0.25
      });
      totalBeatOffset += beats;
      currentBeatInBar += beats;
      stepInBar += 1;
      if (currentBeatInBar >= beatsPerBar && !tokens2.includes("|")) {
        barNum += 1;
        currentBeatInBar = 0;
        stepInBar = 1;
      }
    }
    return steps;
  }
  function syncSequencerState(state) {
    const voice = String(state.active_voice || "lead");
    const score = String(state[voice + "_track"] || "");
    state.active_steps = parseTrackToSteps(
      score,
      Number(state.selected_step_id ?? -1),
      String(state.time_signature || "4/4"),
      Number(state.selected_bar ?? 0)
    );
  }

  // src/voice_source.ts
  var defaultEnvelope = { attack: 0.01, decay: 0.08, sustain: 0.75, release: 0.12 };
  var defaultModEnvelope = { attack: 0.01, decay: 0.24, sustain: 0.25, release: 0.18 };
  var voiceFields = ["volume", "envelope", "envelopes", "filter", "vibrato", "fm", "modulator", "effects"];
  function fields(raw, label, allowed) {
    const value = typeof raw === "string" ? JSON.parse(raw) : raw;
    if (!value || typeof value !== "object" || Array.isArray(value)) throw new Error(`Voice ${label} must be an object`);
    const object = value;
    const unexpected = allowed && Object.keys(object).find((key2) => !allowed.includes(key2));
    if (unexpected) throw new Error(`Unknown Voice ${label} property: ${unexpected}`);
    return object;
  }
  function numeric2(raw, label, fallback) {
    if (raw === void 0 && fallback !== void 0) return fallback;
    if (typeof raw === "string" && /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(raw)) raw = Number(raw);
    if (typeof raw !== "number" || !Number.isFinite(raw)) throw new Error(`Voice ${label} must be numeric`);
    return raw;
  }
  function envelope2(raw, defaults = defaultEnvelope) {
    const object = raw === void 0 ? {} : fields(raw, "envelope", Object.keys(defaults));
    return {
      attack: numeric2(object.attack, "attack", defaults.attack),
      decay: numeric2(object.decay, "decay", defaults.decay),
      sustain: numeric2(object.sustain, "sustain", defaults.sustain),
      release: numeric2(object.release, "release", defaults.release)
    };
  }
  function filter(raw, effect = false) {
    const object = fields(raw, "filter", ["type", "cutoff", "q", "start", "attack", "lfo", "frequency", "resonance"]);
    return {
      type: object.type ?? (effect ? "lowpass" : void 0),
      cutoff: numeric2(object.cutoff ?? object.frequency, "filter cutoff", effect ? 4e3 : void 0),
      q: numeric2(object.q ?? object.resonance, "filter q", 0.7),
      attack: numeric2(object.attack, "filter attack", 0),
      ...object.start === void 0 ? {} : { start: numeric2(object.start, "filter start") },
      ...object.lfo === void 0 ? {} : { lfo: object.lfo }
    };
  }
  function layer(line) {
    if (typeof line !== "string") throw new Error("Voice layers must be text instructions");
    const words = line.trim().split(/\s+/);
    const kind = words.shift();
    if (kind !== "noise" && kind !== "oscillator") throw new Error(`Unknown Voice layer: ${kind}`);
    const wave = kind === "oscillator" ? words.shift() : void 0;
    const attributes = /* @__PURE__ */ new Map();
    for (const word of words) {
      if (word.startsWith("#")) break;
      const [key2, value, extra] = word.split("=");
      if (!["level", "ratio", "detune", "envelope", "filter", "cutoff", "q"].includes(key2))
        throw new Error(`Unknown Voice layer property: ${key2}`);
      if (!value || extra !== void 0 || attributes.has(key2))
        throw new Error(`Invalid or duplicate Voice layer property: ${key2}`);
      attributes.set(key2, value);
    }
    if (kind === "noise" && (attributes.has("ratio") || attributes.has("detune")))
      throw new Error("Voice noise layers have no ratio or detune");
    const filterType = attributes.get("filter");
    if (!filterType && (attributes.has("cutoff") || attributes.has("q")))
      throw new Error("Voice cutoff and q need a layer filter");
    return {
      kind,
      ...kind === "oscillator" ? { wave } : {},
      level: numeric2(attributes.get("level"), "level", 0.5),
      ratio: numeric2(attributes.get("ratio"), "ratio", 1),
      detune: numeric2(attributes.get("detune"), "detune", 0),
      ...attributes.has("envelope") ? { envelope: attributes.get("envelope") } : {},
      ...filterType ? { filter: filter({
        type: filterType,
        cutoff: attributes.get("cutoff") ?? 2e3,
        q: attributes.get("q")
      }) } : {}
    };
  }
  function compileVoice(section, racks) {
    const kv = fields(section.kv, "declaration", voiceFields);
    if (Object.keys(section.series).some((key2) => key2 !== "layers"))
      throw new Error("Voice supports a layers: block");
    if (kv.fm !== void 0 && typeof kv.fm !== "boolean") throw new Error("Voice fm must be a boolean");
    if (kv.modulator !== void 0 && kv.fm !== true) throw new Error("Voice modulator requires fm = true");
    const named = kv.envelopes === void 0 ? {} : fields(kv.envelopes, "named envelopes");
    const voice = {
      volume: numeric2(kv.volume, "volume", 0.22),
      envelope: envelope2(kv.envelope),
      envelopes: Object.fromEntries(Object.entries(named).map(([name2, value]) => [name2, envelope2(value)])),
      layers: (section.series.layers ?? []).map(layer)
    };
    if (kv.filter !== void 0) voice.filter = filter(kv.filter);
    if (kv.vibrato !== void 0) {
      const v = fields(kv.vibrato, "vibrato", ["rate", "depth", "delay", "attack"]);
      voice.vibrato = {
        rate: numeric2(v.rate, "vibrato rate"),
        depth: numeric2(v.depth, "vibrato depth"),
        delay: numeric2(v.delay, "vibrato delay", 0),
        attack: numeric2(v.attack, "vibrato attack", 0)
      };
    }
    if (kv.fm) {
      const fm = kv.modulator === void 0 ? {} : fields(kv.modulator, "modulator", ["ratio", "depth", "envelope"]);
      voice.fm = {
        ratio: numeric2(fm.ratio, "modulator ratio", 2),
        depth: numeric2(fm.depth, "modulator depth", 2),
        envelope: fm.envelope === void 0 ? { ...defaultModEnvelope } : envelope2(fm.envelope)
      };
    }
    if (kv.effects !== void 0) {
      let source = kv.effects;
      if (typeof source === "string" && !source.trimStart().startsWith("{")) {
        const rack = racks.get(source.trim().toLowerCase());
        if (!rack) throw new Error(`Unknown AudioEffects: ${source}`);
        source = rack.kv;
      }
      const effects = fields(source, "effects", ["filter"]);
      voice.effects = { filter: filter(effects.filter, true) };
    }
    validateVoice(voice);
    return voice;
  }
  function formatVoice(name2, voice) {
    const lines = [`@Voice/${name2}`, `volume = ${voice.volume}`, `envelope = ${JSON.stringify(voice.envelope)}`];
    if (Object.keys(voice.envelopes).length) lines.push(`envelopes = ${JSON.stringify(voice.envelopes)}`);
    if (voice.filter) lines.push(`filter = ${JSON.stringify(voice.filter)}`);
    if (voice.effects) lines.push(`effects = ${JSON.stringify(voice.effects)}`);
    if (voice.vibrato) lines.push(`vibrato = ${JSON.stringify(voice.vibrato)}`);
    if (voice.fm) lines.push("fm = true", `modulator = ${JSON.stringify(voice.fm)}`);
    lines.push("layers:");
    for (const item of voice.layers) {
      let line = item.kind === "noise" ? "    noise" : `    oscillator ${item.wave} ratio=${item.ratio} detune=${item.detune}`;
      line += ` level=${item.level}`;
      if (item.envelope) line += ` envelope=${item.envelope}`;
      if (item.filter) line += ` filter=${item.filter.type} cutoff=${item.filter.cutoff} q=${item.filter.q}`;
      lines.push(line);
    }
    return lines.join("\n") + "\n";
  }
  function compileVoiceSource(source) {
    const voices = [];
    if (source.length > 128 * 1024) return { voices, error: "Rune source must be at most 128 KiB of text" };
    const document2 = parseRuneSource(source).sections;
    const racks = new Map(document2.filter((section) => section.kind.toLowerCase() === "audioeffects").map((section) => [section.name.toLowerCase(), section]));
    const sections = document2.filter((section) => section.kind.toLowerCase() === "voice");
    if (sections.length > 64) return { voices, error: "At most 64 Voices may be declared" };
    const names = /* @__PURE__ */ new Set();
    for (const section of sections) {
      const name2 = section.name.toLowerCase();
      try {
        if (!name2) throw new Error("Expected @Voice/<name>");
        if (names.has(name2)) throw new Error(`Duplicate Voice: ${name2}`);
        const definition = compileVoice(section, racks);
        voices.push({ name: name2, definition, source: formatVoice(name2, definition) });
        names.add(name2);
      } catch (error) {
        return { voices: [], error: `@Voice/${name2}: ${error instanceof Error ? error.message : String(error)}` };
      }
    }
    return { voices };
  }

  // src/score_editing.ts
  var TICKS_PER_WHOLE = 16;
  function scoreTokenTicks(token, barTicks) {
    const denominator = Number(token.match(/:([\d.]+)$/)?.[1]) || 8;
    return denominator === 1 ? barTicks : Math.max(1, Math.round(TICKS_PER_WHOLE / denominator));
  }
  function withTicks(token, ticks) {
    return token.replace(/:[\d.]+$/, "") + ":" + TICKS_PER_WHOLE / ticks;
  }
  function isScoreRest(token) {
    return /^(?:-|rest|r|_)(?::|$)/i.test(token);
  }
  function scoreMeasures(score, barTicks) {
    const clean = score.replace(/^\s*#.*$/gm, "").replace(/\s+#.*$/gm, "");
    const tokens2 = (part) => part.trim().match(/\[[^\]]*\](?::[^\s]+)?|\S+/g) ?? [];
    if (clean.includes("|")) return clean.split("|").map(tokens2);
    const measures = [[]];
    let tick = 0;
    for (const token of tokens2(clean)) {
      if (tick >= barTicks) {
        measures.push([]);
        tick = 0;
      }
      measures[measures.length - 1].push(token);
      tick += scoreTokenTicks(token, barTicks);
    }
    return measures;
  }
  function measureSpans(tokens2, barTicks, clip) {
    const spans = [];
    let tick = 0;
    for (const token of tokens2) {
      if (clip && tick >= barTicks) break;
      const duration = scoreTokenTicks(token, barTicks);
      const ticks = clip ? Math.min(duration, barTicks - tick) : duration;
      if (!isScoreRest(token)) spans.push({ token, tick, ticks });
      tick += ticks;
    }
    return spans;
  }
  function appendRests(tokens2, ticks) {
    for (const length of [16, 8, 4, 2, 1]) {
      while (ticks >= length) {
        tokens2.push(withTicks("-", length));
        ticks -= length;
      }
    }
  }
  function serializeMeasure(spans, barTicks, pad) {
    const tokens2 = [];
    let tick = 0;
    for (const span of spans) {
      appendRests(tokens2, span.tick - tick);
      tokens2.push(withTicks(span.token.replace(/\s+/g, ""), span.ticks));
      tick = span.tick + span.ticks;
    }
    if (pad) appendRests(tokens2, barTicks - tick);
    return tokens2.join(" ");
  }
  function scoreTrackPattern(score, barTicks, bars) {
    const measures = scoreMeasures(score, barTicks);
    return Array.from(
      { length: bars },
      (_, index2) => serializeMeasure(measureSpans(measures[index2] ?? [], barTicks, true), barTicks, true)
    ).join(" | ");
  }
  function tokenPitches(token) {
    return token.replace(/:[\d.]+$/, "").replace(/[\[\]]/g, "").split(/[,+]/);
  }
  function scoreLanes(score, barTicks) {
    return score.split("\n").flatMap((line) => {
      if (!/[\[+,]/.test(line)) return [line];
      const measures = scoreMeasures(line, barTicks).map((tokens2) => measureSpans(tokens2, barTicks, false));
      const count = Math.max(1, ...measures.flatMap((spans) => spans.map((span) => tokenPitches(span.token).length)));
      return Array.from({ length: count }, (_, index2) => measures.map((spans) => {
        const part = [];
        for (const span of spans) {
          const pitch = tokenPitches(span.token)[index2];
          if (pitch) part.push({ ...span, token: pitch });
        }
        return serializeMeasure(part, barTicks, false);
      }).join(" | "));
    });
  }
  function scoreTrackMeasures(score, barTicks) {
    return scoreLanes(score, barTicks).map(
      (lane) => scoreMeasures(lane, barTicks).map((tokens2) => tokens2.join(" "))
    );
  }
  function scoreTrackPatterns(score, barTicks, bars) {
    return scoreLanes(score, barTicks).map((lane) => scoreTrackPattern(lane, barTicks, bars));
  }
  function pitchKey(pitch) {
    const match = /^([A-G])([#b]?)(\d+)$/i.exec(pitch);
    if (!match) return pitch.toLowerCase();
    const semitones = { C: 0, D: 2, E: 4, F: 5, G: 7, A: 9, B: 11 };
    const accidental = match[2] === "#" ? 1 : match[2] ? -1 : 0;
    return String(Number(match[3]) * 12 + semitones[match[1].toUpperCase()] + accidental);
  }
  function placeScoreNote(score, barTicks, bars, edit) {
    const { bar, tick, source, resizeBy } = edit;
    if (bar < 1 || bar > bars || tick < 0 || tick >= barTicks) return;
    const lanes = scoreLanes(score, barTicks).map((lane2) => scoreMeasures(lane2, barTicks));
    for (const lane2 of lanes) while (lane2.length < bars) lane2.push([]);
    const sourceSpans = source ? measureSpans(lanes[source.lane]?.[source.bar - 1] ?? [], barTicks, false) : void 0;
    const original = sourceSpans?.find((span) => span.tick === source?.tick);
    if (source && !original) return;
    const originalTicks = original && source ? Math.min(original.ticks, barTicks - source.tick) : 0;
    const targetSpans = lanes.map((lane2, index2) => {
      const spans = measureSpans(lane2[bar - 1] ?? [], barTicks, false);
      return source?.bar === bar && source.lane === index2 ? spans.filter((span) => span.tick !== source.tick) : spans;
    });
    const samePitch = targetSpans.flat().filter((span) => pitchKey(tokenPitches(span.token)[0]) === pitchKey(edit.pitch));
    const next2 = Math.min(barTicks, ...samePitch.filter((span) => span.tick > tick).map((span) => span.tick));
    const requested = source ? originalTicks + (resizeBy ?? 0) : edit.ticks ?? 1;
    const ticks = !source || resizeBy !== void 0 ? Math.max(1, Math.min(next2 - tick, requested)) : requested;
    const overlaps = (span) => tick < span.tick + span.ticks && span.tick < tick + ticks;
    if (tick + ticks > barTicks || samePitch.some(overlaps)) return { ticks, valid: false };
    if (source && source.bar === bar && source.tick === tick && original && tokenPitches(original.token)[0] === edit.pitch && ticks === originalTicks) return { ticks, valid: true, lane: source.lane };
    const preferred = source?.lane ?? 0;
    let lane = targetSpans[preferred] && !targetSpans[preferred].some(overlaps) ? preferred : targetSpans.findIndex((spans) => !spans.some(overlaps));
    if (lane === -1) {
      lane = lanes.length;
      lanes.push(Array.from({ length: bars }, () => []));
      targetSpans.push([]);
    }
    if (source && sourceSpans) {
      const remaining = sourceSpans.filter((span) => span.tick !== source.tick);
      lanes[source.lane][source.bar - 1] = [serializeMeasure(remaining, barTicks, false)];
    }
    const target = targetSpans[lane];
    target.push({ token: edit.pitch, tick, ticks });
    target.sort((a, b) => a.tick - b.tick);
    lanes[lane][bar - 1] = [serializeMeasure(target, barTicks, false)];
    const joined = lanes.map((measures) => Array.from(measures, (tokens2) => tokens2?.join(" ") || "").join(" | ").trim());
    while (joined.length > 1 && !/[^|\s]/.test(joined[joined.length - 1])) joined.pop();
    return { ticks, valid: true, lane, score: joined.join("\n") };
  }
  function removeScoreNote(score, barTicks, bars, bar, tick, lane) {
    const lanes = scoreLanes(score, barTicks);
    if (bar < 1 || bar > bars || lanes[lane] === void 0) return;
    const measures = scoreMeasures(lanes[lane], barTicks);
    const spans = measureSpans(measures[bar - 1] ?? [], barTicks, false);
    const remaining = spans.filter((span) => span.tick !== tick);
    if (remaining.length === spans.length) return;
    while (measures.length < bars) measures.push([]);
    measures[bar - 1] = [serializeMeasure(remaining, barTicks, false)];
    lanes[lane] = measures.map((tokens2) => tokens2.join(" ")).join(" | ").trim();
    while (lanes.length > 1 && !/[^|\s]/.test(lanes[lanes.length - 1])) lanes.pop();
    return lanes.join("\n");
  }
  function pasteScoreNotes(score, barTicks, bars, start, notes) {
    const lanes = scoreLanes(score, barTicks).map((lane) => scoreMeasures(lane, barTicks));
    const measures = /* @__PURE__ */ new Map();
    for (const note of notes) {
      const column = start + note.offset;
      const bar = Math.floor(column / barTicks);
      const tick = column % barTicks;
      if (bar < 0 || bar >= bars || tick + note.ticks > barTicks) return { error: "bars" };
      let spans = measures.get(bar);
      if (!spans) {
        spans = lanes.map((lane2) => measureSpans(lane2[bar] ?? [], barTicks, false));
        measures.set(bar, spans);
      }
      const pitch = pitchKey(note.pitch);
      const overlaps = (span) => tick < span.tick + span.ticks && span.tick < tick + note.ticks;
      if (spans.some((lane2) => lane2.some((span) => overlaps(span) && pitchKey(tokenPitches(span.token)[0]) === pitch))) {
        return { error: "overlap" };
      }
      let lane = spans.findIndex((part) => !part.some(overlaps));
      if (lane === -1) {
        lane = spans.length;
        lanes.push([]);
        for (const measure of measures.values()) measure.push([]);
      }
      spans[lane].push({ token: note.pitch, tick, ticks: note.ticks });
    }
    for (const [bar, spans] of measures) {
      for (const [index2, lane] of spans.entries()) {
        lane.sort((a, b) => a.tick - b.tick);
        lanes[index2][bar] = [serializeMeasure(lane, barTicks, false)];
      }
    }
    for (const lane of lanes) while (lane.length < bars) lane.push([]);
    return { score: lanes.map((lane) => Array.from(lane, (tokens2) => tokens2?.join(" ") ?? "").join(" | ").trim()).join("\n") };
  }

  // src/expression.ts
  var hostExpressions = /* @__PURE__ */ new Map([
    ["dom.bounds", (id) => typeof document === "undefined" ? null : document.getElementById(String(id))?.getBoundingClientRect() ?? null],
    ["voice.compile", (source) => compileVoiceSource(String(source ?? ""))],
    ["score.measures", (score, ticks) => scoreTrackMeasures(String(score), Number(ticks))],
    ["score.patterns", (score, ticks, bars) => scoreTrackPatterns(String(score), Number(ticks), Number(bars))],
    ["score.note_ticks", (token, ticks) => scoreTokenTicks(String(token), Number(ticks))],
    ["score.place_note", (score, ticks, bars, edit) => placeScoreNote(String(score), Number(ticks), Number(bars), edit)],
    ["score.paste_notes", (score, ticks, bars, start, notes) => pasteScoreNotes(String(score), Number(ticks), Number(bars), Number(start), notes)],
    ["score.remove_note", (score, ticks, bars, bar, tick, lane) => removeScoreNote(String(score), Number(ticks), Number(bars), Number(bar), Number(tick), Number(lane))]
  ]);
  var MAX_DEPTH2 = 64;
  var voxelFunctions = {
    voxel_world: (width, height, depth, materials, options) => voxelWorld(width, height, depth, materials, options),
    side_level: (fg, bg, options) => sideLevel(fg, bg, options),
    nearby: (entities, position, radius) => nearby(entities, position, radius),
    entity_group: (entities) => entityGroup(entities),
    voxel_generate: (seed, biome) => voxelGenerate(seed, biome),
    voxel_move: (world, player, dx, dy, jump, movement) => voxelMove(world, player, dx, dy, jump, movement),
    voxel_target: (world, player) => voxelTarget(world, player),
    voxel_mine: (world, player) => voxelMine(world, player),
    voxel_get: (world, x, y, z) => voxelRead(world, x, y, z),
    voxel_fill: (world, from, size, block) => voxelFill(world, from, size, block)
  };
  var voxelArity = {
    voxel_world: [4, 5],
    side_level: [1, 3],
    nearby: [3, 3],
    entity_group: [0, 1],
    voxel_generate: [1, 2],
    voxel_move: [4, 6],
    voxel_target: [2, 2],
    voxel_mine: [2, 2],
    voxel_get: [4, 4],
    voxel_fill: [4, 4]
  };
  function tryParseLiteral2(expr, scope) {
    const trimmed = String(expr || "").trim();
    if (trimmed === "") return void 0;
    if (trimmed === "true") return true;
    if (trimmed === "false") return false;
    if (trimmed === "null") return null;
    if (!Number.isNaN(Number(trimmed)) && /^-?\d+(\.\d+)?$/.test(trimmed))
      return Number(trimmed);
    if (trimmed.startsWith('"') && trimmed.endsWith('"') || trimmed.startsWith("'") && trimmed.endsWith("'")) {
      if (trimmed.startsWith('"')) {
        try {
          return JSON.parse(trimmed);
        } catch (_) {
        }
      }
      return normalizeLiteral2(trimmed);
    }
    if (trimmed.startsWith("[") || trimmed.startsWith("{")) {
      try {
        const keys2 = scope ? Object.keys(scope).filter(
          (k) => k !== "this" && /^[a-zA-Z_$][0-9a-zA-Z_$]*$/.test(k)
        ) : [];
        const vals = keys2.map((k) => scope[k]);
        return new Function(...keys2, `return (${trimmed});`)(...vals);
      } catch (_err) {
        if (_err instanceof GuppieCollectionError) throw _err;
        return void 0;
      }
    }
    return void 0;
  }
  function resolvePath2(expr, scope) {
    const segments = splitPathSegments2(expr);
    if (!segments.length) return void 0;
    let current = scope[segments[0]];
    if (current === void 0) return void 0;
    for (let i = 1; i < segments.length; i += 1) {
      const segment = segments[i];
      if (current === null || current === void 0) return void 0;
      if ((Array.isArray(current) || typeof current === "string") && segment === "length") {
        current = current.length;
      } else if (Array.isArray(current) && segment.startsWith("[].(") && segment.endsWith(")")) {
        const condition = segment.slice(4, -1);
        const match = current.find((item) => {
          const innerScope = Object.assign({}, scope, { it: item });
          return Boolean(evaluateExpression2(condition, innerScope, 0));
        });
        if (match !== void 0) current = match;
        else return void 0;
      } else if (segment.startsWith("[") && segment.endsWith("]")) {
        const innerExpr = segment.slice(1, -1);
        const lookup = evaluateExpression2(innerExpr, scope, 0);
        current = current[valueToString2(lookup)];
      } else {
        current = current[segment];
      }
    }
    return current;
  }
  function resolveValue2(expr, scope) {
    const literal = tryParseLiteral2(expr, scope);
    if (literal !== void 0) return literal;
    const pathValue = resolvePath2(expr, scope);
    if (pathValue !== void 0) return pathValue;
    if (expr.includes(".") || expr.includes("[")) return void 0;
    return normalizeLiteral2(expr);
  }
  var entityConstructionDepth = 0;
  function parseHelperCall(expr) {
    const trimmed = String(expr || "").trim();
    if (!trimmed) return null;
    const context = currentContext();
    if (!context) return null;
    const { helperDefinitions } = context;
    const parenMatch = trimmed.match(/^([A-Za-z_][\w.-]*)\(([\s\S]*)\)$/);
    if (parenMatch && helperDefinitions[callableName(parenMatch[1], "helper")]) {
      let depth = 0;
      let inQuote = null;
      let singleCall = true;
      const openIdx = parenMatch[1].length;
      for (let i = openIdx; i < trimmed.length; i++) {
        const ch = trimmed[i];
        if (inQuote) {
          if (ch === "\\") {
            i++;
            continue;
          }
          if (ch === inQuote) inQuote = null;
          continue;
        }
        if (ch === '"' || ch === "'") {
          inQuote = ch;
          continue;
        }
        if (ch === "(") depth++;
        else if (ch === ")") {
          depth--;
          if (depth === 0 && i < trimmed.length - 1) {
            singleCall = false;
            break;
          }
        }
      }
      if (singleCall) {
        return {
          name: callableName(parenMatch[1], "helper"),
          args: parenMatch[2] ? splitTopLevel2(parenMatch[2], ",") : []
        };
      }
    }
    const firstSpace = trimmed.indexOf(" ");
    if (firstSpace > 0) {
      const name2 = trimmed.slice(0, firstSpace);
      if (helperDefinitions[callableName(name2, "helper")]) {
        return {
          name: callableName(name2, "helper"),
          args: trimmed.slice(firstSpace + 1).split(/\s+/).filter(Boolean)
        };
      }
    }
    if (helperDefinitions[callableName(trimmed, "helper")]) {
      return { name: callableName(trimmed, "helper"), args: [] };
    }
    return null;
  }
  function callHelper(name2, args, scope, depth) {
    const { helperDefinitions } = ctx();
    const helper = helperDefinitions[name2];
    if (!helper) return void 0;
    if (helper.entity) {
      if (args.length > 2) throw new Error(`${name2} accepts id and optional fields`);
      if (typeof args[0] !== "string" || !args[0]) throw new Error(`${name2} requires a nonempty stable string id`);
      const fields2 = args[1] === void 0 ? {} : args[1];
      if (!fields2 || typeof fields2 !== "object" || Array.isArray(fields2)) throw new Error(`${name2} fields must be a record`);
      for (const key2 of Object.keys(fields2)) {
        if (!Object.prototype.hasOwnProperty.call(helper.entity, key2)) throw new Error(`Unknown ${name2} field: ${key2}`);
      }
      if (entityConstructionDepth >= MAX_DEPTH2) throw new Error(`Entity composition is too deep or cyclic: ${name2}`);
      entityConstructionDepth++;
      try {
        const value = { id: args[0], __type: name2 };
        for (const [key2, expression] of Object.entries(helper.entity)) {
          value[key2] = Object.prototype.hasOwnProperty.call(fields2, key2) ? Reflect.get(fields2, key2) : evaluateExpression2(expression, { id: args[0] }, depth + 1);
        }
        return value;
      } finally {
        entityConstructionDepth--;
      }
    }
    const helperLocals = helper.scope ? {} : Object.assign({}, scope);
    (helper.params || []).forEach((param, index2) => {
      helperLocals[param] = args[index2];
    });
    const result = inLogicScope(name2, helper, void 0, () => {
      if (helper.steps && helper.steps.length > 0) {
        return executeHelperSteps(helper.steps, helperLocals);
      }
      for (const line of helper.body || []) {
        const trimmed = String(line || "").trim();
        if (trimmed.startsWith("return ")) {
          return evaluateExpression2(
            trimmed.slice(7),
            buildScope(helperLocals),
            depth
          );
        }
      }
      return void 0;
    });
    return helper.scope && ctx().logicOwner !== helper.scope ? readonlyModuleValue(result, helper.scope) : result;
  }
  var exprCache = /* @__PURE__ */ new Map();
  var helperContextIds = /* @__PURE__ */ new WeakMap();
  var nextHelperContextId = 1;
  var MAX_CACHE_SIZE = 8192;
  function compilePath(expr) {
    const segments = splitPathSegments2(expr);
    if (!segments.length) return () => void 0;
    if (segments.length === 1 && !segments[0].includes("[")) {
      const key2 = segments[0];
      return (scope) => scope?.[key2];
    }
    if (segments.length === 2 && !segments[0].includes("[") && !segments[1].includes("[")) {
      const k0 = segments[0];
      const k1 = segments[1];
      if (k1 === "length") {
        return (scope) => {
          const obj = scope?.[k0];
          return Array.isArray(obj) ? obj.length : obj?.length;
        };
      }
      return (scope) => {
        const obj = scope?.[k0];
        return obj?.[k1];
      };
    }
    if (segments.length === 3 && !segments[0].includes("[") && !segments[1].includes("[") && !segments[2].includes("[")) {
      const k0 = segments[0];
      const k1 = segments[1];
      const k2 = segments[2];
      if (k2 === "length") {
        return (scope) => {
          const o0 = scope?.[k0];
          const obj = o0?.[k1];
          return Array.isArray(obj) ? obj.length : obj?.length;
        };
      }
      return (scope) => {
        const o0 = scope?.[k0];
        checkGuppieModelReference(o0, k1);
        const o1 = o0?.[k1];
        return o1?.[k2];
      };
    }
    const compiledSteps = segments.map((segment) => {
      if (segment === "length") {
        return (current) => Array.isArray(current) ? current.length : current?.length;
      }
      if (segment.startsWith("[].(") && segment.endsWith(")")) {
        const cond = compileExpression(segment.slice(4, -1));
        return (current, scope) => {
          if (!Array.isArray(current)) return void 0;
          return current.find((item) => {
            const innerScope = Object.assign({}, scope, { it: item });
            return Boolean(cond(innerScope));
          });
        };
      }
      if (segment.startsWith("[") && segment.endsWith("]")) {
        const inner = compileExpression(segment.slice(1, -1));
        return (current, scope) => {
          if (current === null || current === void 0) return void 0;
          const lookup = inner(scope);
          if (Array.isArray(current) && currentContext()?.guppieLocalArrays?.has(current) && (typeof lookup !== "number" || !Number.isFinite(lookup) || !Number.isInteger(lookup) || lookup < 0 || lookup >= current.length)) {
            throw new GuppieCollectionError("invalid index for local array");
          }
          return current[valueToString2(lookup)];
        };
      }
      return (current) => {
        if (current === null || current === void 0) return void 0;
        return current[segment];
      };
    });
    return (scope) => {
      let current = scope;
      for (let i = 0; i < compiledSteps.length; i++) {
        if (current === null || current === void 0) return void 0;
        if (i < compiledSteps.length - 1 && !segments[i].startsWith("[")) {
          checkGuppieModelReference(current, segments[i]);
        }
        current = compiledSteps[i](current, scope);
      }
      return current;
    };
  }
  function compileResolveValue(expr) {
    const trimmed = expr.trim();
    if (trimmed.startsWith("[") || trimmed.startsWith("{")) {
      return (scope) => resolveValue2(trimmed, scope);
    }
    const literal = tryParseLiteral2(trimmed);
    if (literal !== void 0) {
      return () => literal;
    }
    if (trimmed.includes(".") || trimmed.includes("[")) {
      const pathFn = compilePath(trimmed);
      return (scope) => pathFn(scope);
    }
    const fallback = normalizeLiteral2(trimmed);
    return (scope) => {
      if (scope && scope[trimmed] !== void 0) {
        return scope[trimmed];
      }
      return fallback;
    };
  }
  function compileExpression(expr, depth = 0) {
    if (depth > MAX_DEPTH2) return () => void 0;
    const nextDepth = depth + 1;
    let trimmed = String(expr || "").trim();
    if (!trimmed) return () => void 0;
    if (trimmed === "true") return () => true;
    if (trimmed === "false") return () => false;
    if (trimmed === "null") return () => null;
    if (/^-?\d+(\.\d+)?$/.test(trimmed)) {
      const n = Number(trimmed);
      return () => n;
    }
    if (/^[A-Za-z_$][\w$]*(?:\.[A-Za-z_$][\w$]*|\[\d+\])*$/.test(trimmed)) {
      const pathFn = compilePath(trimmed);
      if (!trimmed.includes(".") && !trimmed.includes("[")) {
        const fallback = normalizeLiteral2(trimmed);
        return (scope) => {
          const val = pathFn(scope);
          if (val === void 0 && (currentContext()?.guppieImplicitNumbers?.has(trimmed) || currentContext()?.guppieNumericState && Object.prototype.hasOwnProperty.call(scope, trimmed))) return void 0;
          return val !== void 0 ? val : fallback;
        };
      }
      return (scope) => pathFn(scope);
    }
    const context = currentContext();
    const core = compileCoreExpression(trimmed, (name2) => {
      const host = hostExpressions.get(name2);
      if (host) return (_scope, args) => host(...args);
      if (!context) return void 0;
      const helper = callableName(name2, "helper");
      if (!context.helperDefinitions[helper]) return void 0;
      return (scope, args) => callHelper(helper, args, scope, nextDepth);
    }, (index2, target, literal) => {
      if (context?.guppieCheckedLiteralArrays && (literal || context.guppieLocalArrays?.has(target)) && (typeof index2 !== "number" || !Number.isFinite(index2) || !Number.isInteger(index2) || index2 < 0 || index2 >= target.length)) {
        throw new GuppieCollectionError(`invalid index for ${literal ? "array literal" : "local array"}`);
      }
    });
    if (core) return core;
    if (trimmed.startsWith('"')) {
      try {
        const literal = JSON.parse(trimmed);
        if (typeof literal === "string") return () => literal;
      } catch (_) {
      }
    }
    if (trimmed.startsWith("@")) {
      let selector = "";
      let rest = "";
      if (trimmed.startsWith("@[")) {
        const closeIdx = trimmed.indexOf("]");
        if (closeIdx > 1) {
          selector = trimmed.slice(2, closeIdx);
          rest = trimmed.slice(closeIdx + 1);
        }
      } else {
        const match = trimmed.match(/^@([\w-]+)(.*)$/);
        if (match) {
          selector = "." + match[1];
          rest = match[2];
        }
      }
      if (selector) {
        const cRest = rest ? compilePath(rest.startsWith(".") ? rest.slice(1) : rest) : null;
        return () => {
          if (typeof document !== "undefined") {
            const el = document.querySelector(selector);
            if (el) {
              if (!cRest) return el;
              return cRest(el);
            }
          }
          return void 0;
        };
      }
    }
    let parenStripped = false;
    while (trimmed.startsWith("(") && trimmed.endsWith(")")) {
      let d = 0;
      let matched = true;
      for (let i = 0; i < trimmed.length - 1; i += 1) {
        if (trimmed[i] === "(") d += 1;
        if (trimmed[i] === ")") d -= 1;
        if (d === 0) {
          matched = false;
          break;
        }
      }
      if (!matched) break;
      trimmed = trimmed.slice(1, -1).trim();
      parenStripped = true;
    }
    if (parenStripped) {
      return compileExpression(trimmed, nextDepth);
    }
    if (trimmed.startsWith("!")) {
      const inner = compileExpression(trimmed.slice(1).trim(), nextDepth);
      return (scope) => !Boolean(inner(scope));
    }
    for (const [name2, fn] of Object.entries(voxelFunctions)) {
      if (trimmed.startsWith(name2 + "(") && trimmed.endsWith(")")) {
        const parts = splitTopLevel2(trimmed.slice(name2.length + 1, -1), ",");
        const [required, maximum] = voxelArity[name2];
        if (parts.length < required || parts.length > maximum) throw new Error(`${name2} needs ${required}-${maximum} arguments`);
        const args = parts.map((part) => compileExpression(part, nextDepth));
        return (scope) => fn(...args.map((arg) => arg(scope)));
      }
    }
    if (trimmed.startsWith("map_spawn(") && trimmed.endsWith(")")) {
      const name2 = compileExpression(trimmed.slice(10, -1), nextDepth);
      return (scope) => mapSpawn(String(name2(scope)));
    }
    if (trimmed.startsWith("collide(") && trimmed.endsWith(")")) {
      const parts = splitTopLevel2(trimmed.slice(8, -1), ",");
      if (parts.length >= 2) {
        const cA = compileExpression(parts[0], nextDepth);
        const cB = compileExpression(parts[1], nextDepth);
        const cW = parts.length >= 3 ? compileExpression(parts[2], nextDepth) : null;
        const cH = parts.length >= 4 ? compileExpression(parts[3], nextDepth) : null;
        return (scope) => {
          const a = cA(scope);
          const b = cB(scope);
          const w = cW ? Number(cW(scope)) : 20;
          const h = cH ? Number(cH(scope)) : w;
          if (a && b && typeof a === "object" && typeof b === "object" && a.x !== void 0 && a.y !== void 0 && b.x !== void 0 && b.y !== void 0) {
            return Math.abs(Number(a.x) - Number(b.x)) < w && Math.abs(Number(a.y) - Number(b.y)) < h;
          }
          return false;
        };
      }
    }
    if (trimmed.startsWith("clamp(") && trimmed.endsWith(")")) {
      const parts = splitTopLevel2(trimmed.slice(6, -1), ",");
      if (parts.length === 3) {
        const cV = compileExpression(parts[0], nextDepth);
        const cMin = compileExpression(parts[1], nextDepth);
        const cMax = compileExpression(parts[2], nextDepth);
        return (scope) => {
          const v = Number(cV(scope));
          const min = Number(cMin(scope));
          const max = Number(cMax(scope));
          return Math.min(Math.max(v, min), max);
        };
      }
    }
    if (trimmed.startsWith("abs(") && trimmed.endsWith(")")) {
      const cVal = compileExpression(trimmed.slice(4, -1), nextDepth);
      return (scope) => Math.abs(Number(cVal(scope)));
    }
    if (trimmed.startsWith("floor(") && trimmed.endsWith(")")) {
      const cVal = compileExpression(trimmed.slice(6, -1), nextDepth);
      return (scope) => Math.floor(Number(cVal(scope)));
    }
    if (trimmed.startsWith("sqrt(") && trimmed.endsWith(")")) {
      const cVal = compileExpression(trimmed.slice(5, -1), nextDepth);
      return (scope) => Math.sqrt(Number(cVal(scope)));
    }
    if (trimmed.startsWith("sin(") && trimmed.endsWith(")")) {
      const cVal = compileExpression(trimmed.slice(4, -1), nextDepth);
      return (scope) => Math.sin(Number(cVal(scope)) * Math.PI / 180);
    }
    if (trimmed.startsWith("cos(") && trimmed.endsWith(")")) {
      const cVal = compileExpression(trimmed.slice(4, -1), nextDepth);
      return (scope) => Math.cos(Number(cVal(scope)) * Math.PI / 180);
    }
    if (trimmed.startsWith("atan2(") && trimmed.endsWith(")")) {
      const parts = splitTopLevel2(trimmed.slice(6, -1), ",");
      if (parts.length === 2) {
        const cDy = compileExpression(parts[0], nextDepth);
        const cDx = compileExpression(parts[1], nextDepth);
        return (scope) => {
          const dy = Number(cDy(scope));
          const dx = Number(cDx(scope));
          let deg = Math.atan2(dy, dx) * 180 / Math.PI;
          if (deg < 0) deg += 360;
          return deg;
        };
      }
    }
    if (trimmed.startsWith("distance(") && trimmed.endsWith(")")) {
      const parts = splitTopLevel2(trimmed.slice(9, -1), ",");
      if (parts.length === 2) {
        const cA = compileExpression(parts[0], nextDepth);
        const cB = compileExpression(parts[1], nextDepth);
        return (scope) => {
          const a = cA(scope);
          const b = cB(scope);
          if (a && b && typeof a === "object" && typeof b === "object" && a.x !== void 0 && a.y !== void 0 && b.x !== void 0 && b.y !== void 0) {
            const dx = Number(a.x) - Number(b.x);
            const dy = Number(a.y) - Number(b.y);
            return Math.sqrt(dx * dx + dy * dy);
          }
          return 0;
        };
      } else if (parts.length === 4) {
        const cAx = compileExpression(parts[0], nextDepth);
        const cAy = compileExpression(parts[1], nextDepth);
        const cBx = compileExpression(parts[2], nextDepth);
        const cBy = compileExpression(parts[3], nextDepth);
        return (scope) => {
          const dx = Number(cAx(scope)) - Number(cBx(scope));
          const dy = Number(cAy(scope)) - Number(cBy(scope));
          return Math.sqrt(dx * dx + dy * dy);
        };
      }
    }
    if (trimmed.startsWith("angle_to(") && trimmed.endsWith(")")) {
      const parts = splitTopLevel2(trimmed.slice(9, -1), ",");
      if (parts.length === 2) {
        const cA = compileExpression(parts[0], nextDepth);
        const cB = compileExpression(parts[1], nextDepth);
        return (scope) => {
          const a = cA(scope);
          const b = cB(scope);
          if (a && b && typeof a === "object" && typeof b === "object" && a.x !== void 0 && a.y !== void 0 && b.x !== void 0 && b.y !== void 0) {
            let deg = Math.atan2(Number(b.y) - Number(a.y), Number(b.x) - Number(a.x)) * 180 / Math.PI;
            if (deg < 0) deg += 360;
            return deg;
          }
          return 0;
        };
      }
    }
    if (trimmed.startsWith("slide(") && trimmed.endsWith(")")) {
      const parts = splitTopLevel2(trimmed.slice(6, -1), ",");
      if (parts.length >= 4) {
        const cPx = compileExpression(parts[0], nextDepth);
        const cPy = compileExpression(parts[1], nextDepth);
        const cDx = compileExpression(parts[2], nextDepth);
        const cDy = compileExpression(parts[3], nextDepth);
        const cR = parts.length >= 5 ? compileExpression(parts[4], nextDepth) : null;
        return (scope) => {
          const px = Number(cPx(scope));
          const py = Number(cPy(scope));
          const dx = Number(cDx(scope));
          const dy = Number(cDy(scope));
          const r = cR ? Number(cR(scope)) : 0.25;
          return slide(px, py, dx, dy, r);
        };
      }
    }
    if (trimmed.startsWith("sees(") && trimmed.endsWith(")")) {
      const parts = splitTopLevel2(trimmed.slice(5, -1), ",");
      if (parts.length === 2) {
        const cA = compileExpression(parts[0], nextDepth);
        const cB = compileExpression(parts[1], nextDepth);
        return (scope) => {
          const a = cA(scope);
          const b = cB(scope);
          if (!a || !b) return false;
          return sees(Number(a.x), Number(a.y), Number(b.x), Number(b.y));
        };
      } else if (parts.length >= 4) {
        const cX1 = compileExpression(parts[0], nextDepth);
        const cY1 = compileExpression(parts[1], nextDepth);
        const cX2 = compileExpression(parts[2], nextDepth);
        const cY2 = compileExpression(parts[3], nextDepth);
        return (scope) => {
          return sees(
            Number(cX1(scope)),
            Number(cY1(scope)),
            Number(cX2(scope)),
            Number(cY2(scope))
          );
        };
      }
    }
    if (trimmed.startsWith("random(") && trimmed.endsWith(")")) {
      const parts = splitTopLevel2(trimmed.slice(7, -1), ",");
      if (parts.length >= 2) {
        const cMin = compileExpression(parts[0], nextDepth);
        const cMax = compileExpression(parts[1], nextDepth);
        const cSeed = parts.length >= 3 ? compileExpression(parts[2], nextDepth) : null;
        return (scope) => {
          const min = Number(cMin(scope));
          const max = Number(cMax(scope));
          return randomInt(min, max, cSeed ? Number(cSeed(scope)) : void 0);
        };
      }
    }
    for (const name2 of ["shuffle", "pick"]) {
      if (trimmed.startsWith(name2 + "(") && trimmed.endsWith(")")) {
        const parts = splitTopLevel2(trimmed.slice(name2.length + 1, -1), ",");
        const cValues = compileExpression(parts[0], nextDepth);
        const cSeed = parts.length > 1 ? compileExpression(parts[1], nextDepth) : null;
        return (scope) => {
          const values = cValues(scope);
          if (!Array.isArray(values)) return void 0;
          const seed = cSeed ? Number(cSeed(scope)) : randomInt(0, 2147483647);
          return name2 === "shuffle" ? shuffled(values, seed) : values.length ? values[randomInt(0, values.length - 1, seed)] : null;
        };
      }
    }
    if (trimmed.startsWith("url_encode(") && trimmed.endsWith(")")) {
      const value = compileExpression(trimmed.slice(11, -1), nextDepth);
      return (scope) => encodeURIComponent(String(value(scope) ?? ""));
    }
    if (trimmed.startsWith("min(") && trimmed.endsWith(")")) {
      const cParts = splitTopLevel2(trimmed.slice(4, -1), ",").map((p) => compileExpression(p, nextDepth));
      return (scope) => Math.min(...cParts.map((fn) => Number(fn(scope))));
    }
    if (trimmed.startsWith("max(") && trimmed.endsWith(")")) {
      const cParts = splitTopLevel2(trimmed.slice(4, -1), ",").map((p) => compileExpression(p, nextDepth));
      return (scope) => Math.max(...cParts.map((fn) => Number(fn(scope))));
    }
    if (trimmed.startsWith("storage.get(") || trimmed.startsWith("local_storage.get(") || trimmed.startsWith("localStorage.get(")) {
      const callEnd = trimmed.lastIndexOf(")");
      const callPart = trimmed.slice(0, callEnd + 1);
      const trailingProp = trimmed.slice(callEnd + 1).trim();
      const inner = callPart.slice(callPart.indexOf("(") + 1, -1);
      const parts = splitTopLevel2(inner, ",");
      const cKey = compileExpression(parts[0], nextDepth);
      const cDef = parts.length > 1 ? compileExpression(parts[1], nextDepth) : null;
      return (scope) => {
        const key2 = String(cKey(scope));
        const defVal = cDef ? cDef(scope) : null;
        const item = getStorageItem(key2);
        let result = defVal;
        if (item !== null) {
          try {
            result = JSON.parse(item);
          } catch {
            result = item;
          }
        }
        if (trailingProp.startsWith(".") && result && typeof result === "object") {
          const prop = trailingProp.slice(1);
          return result[prop];
        }
        return result;
      };
    }
    if (trimmed.startsWith("storage.has(") || trimmed.startsWith("local_storage.has(") || trimmed.startsWith("localStorage.has(")) {
      const inner = trimmed.slice(trimmed.indexOf("(") + 1, -1);
      const cKey = compileExpression(inner, nextDepth);
      return (scope) => hasStorageItem(String(cKey(scope)));
    }
    const partPrefix = trimmed.startsWith("partition.") ? "partition." : trimmed.startsWith("partial.") ? "partial." : null;
    if (partPrefix && trimmed.endsWith(")")) {
      const parenIdx = trimmed.indexOf("(");
      if (parenIdx > partPrefix.length) {
        const method = trimmed.slice(partPrefix.length, parenIdx).trim();
        const inner = trimmed.slice(parenIdx + 1, -1).trim();
        if (method === "list" && !inner) {
          return () => partitionManager().list();
        }
        if (method === "active" && !inner) {
          return () => partitionManager().active();
        }
        if (inner) {
          const cName = compileExpression(inner, nextDepth);
          if (method === "loaded") {
            return (scope) => partitionManager().isLoaded(String(cName(scope)));
          }
          if (method === "loading") {
            return (scope) => partitionManager().isLoading(String(cName(scope)));
          }
          if (method === "status") {
            return (scope) => partitionManager().status(String(cName(scope)));
          }
          if (method === "error") {
            return (scope) => partitionManager().error(String(cName(scope)));
          }
          if (method === "label") {
            return (scope) => partitionManager().label(String(cName(scope)));
          }
          if (method === "data") {
            return (scope) => partitionManager().data(String(cName(scope)));
          }
        }
      }
    }
    const helperCall = parseHelperCall(trimmed);
    if (helperCall) {
      const cArgs = helperCall.args.map((arg) => compileExpression(arg, nextDepth));
      const name2 = helperCall.name;
      return (scope) => callHelper(name2, cArgs.map((fn) => fn(scope)), scope, nextDepth);
    }
    const methodMatch = trimmed.match(
      /^(.+?)\.(any|mask|filter|find|max)(?:\((.*)\)|\s+(.+?))(?:\.(length))?$/
    );
    if (methodMatch) {
      const [, receiver, method, parenArgs, spaceArgs, trailingProp] = methodMatch;
      const argsStr = (parenArgs !== void 0 ? parenArgs : spaceArgs).trim();
      const cReceiver = compileExpression(receiver, nextDepth);
      if (method === "mask") {
        const cArg = compileExpression(argsStr, nextDepth);
        return (scope) => {
          const collection = cReceiver(scope);
          if (!Array.isArray(collection)) return void 0;
          const player = valueToString2(cArg(scope));
          return collection.reduce(
            (acc, cell, i) => {
              return valueToString2(cell) === player ? acc | 1 << i : acc;
            },
            0
          );
        };
      }
      const arrowMatch = argsStr.match(/^(\w+)\s*=>\s*(.+)$/);
      const [paramName, predExpr] = arrowMatch ? [arrowMatch[1], arrowMatch[2]] : ["it", argsStr];
      const cPred = compileExpression(predExpr, nextDepth);
      return (scope) => {
        const collection = cReceiver(scope);
        if (!Array.isArray(collection)) return void 0;
        let result = void 0;
        if (method === "any") {
          result = collection.some((item) => {
            const innerScope = Object.assign({}, scope, { [paramName]: item });
            return Boolean(cPred(innerScope));
          });
        } else if (method === "filter") {
          result = collection.filter((item) => {
            const innerScope = Object.assign({}, scope, { [paramName]: item });
            return Boolean(cPred(innerScope));
          });
        } else if (method === "find") {
          result = collection.find((item) => {
            const innerScope = Object.assign({}, scope, { [paramName]: item });
            return Boolean(cPred(innerScope));
          });
        } else if (method === "max") {
          result = collection.reduce(
            (max, item) => {
              const innerScope = Object.assign({}, scope, { [paramName]: item });
              const val = cPred(innerScope);
              return max === void 0 || val > max ? val : max;
            },
            void 0
          );
        }
        if (trailingProp === "length" && result !== void 0 && result.length !== void 0) {
          return result.length;
        }
        return result;
      };
    }
    if (includesTopLevel2(trimmed, " ? ")) {
      const parts = splitTopLevel2(trimmed, " ? ");
      const condition = parts[0];
      const rest = parts.slice(1).join(" ? ");
      if (includesTopLevel2(rest, " : ")) {
        const colonParts = splitTopLevel2(rest, " : ");
        const cCond = compileExpression(condition, nextDepth);
        const cTrue = compileExpression(colonParts[0], nextDepth);
        const cFalse = compileExpression(colonParts.slice(1).join(" : "), nextDepth);
        return (scope) => Boolean(cCond(scope)) ? cTrue(scope) : cFalse(scope);
      }
    }
    if (includesTopLevel2(trimmed, " ?? ")) {
      const parts = splitTopLevel2(trimmed, " ?? ");
      const leftRaw = parts[0].trim();
      const cLeft = compileExpression(leftRaw, nextDepth);
      const cRight = compileExpression(parts.slice(1).join(" ?? "), nextDepth);
      return (scope) => {
        let left = cLeft(scope);
        if (typeof left === "string" && left === leftRaw && resolvePath2(leftRaw, scope) === void 0 && tryParseLiteral2(leftRaw, scope) === void 0) {
          left = void 0;
        }
        if (left !== void 0 && left !== null && left !== "") {
          return left;
        }
        return cRight(scope);
      };
    }
    if (includesTopLevel2(trimmed, " or ")) {
      const cParts = splitTopLevel2(trimmed, " or ").map((p) => compileExpression(p, nextDepth));
      return (scope) => cParts.some((fn) => Boolean(fn(scope)));
    }
    if (includesTopLevel2(trimmed, " || ")) {
      const cParts = splitTopLevel2(trimmed, " || ").map((p) => compileExpression(p, nextDepth));
      return (scope) => cParts.some((fn) => Boolean(fn(scope)));
    }
    if (includesTopLevel2(trimmed, " and ")) {
      const cParts = splitTopLevel2(trimmed, " and ").map((p) => compileExpression(p, nextDepth));
      return (scope) => cParts.every((fn) => Boolean(fn(scope)));
    }
    if (includesTopLevel2(trimmed, " && ")) {
      const cParts = splitTopLevel2(trimmed, " && ").map((p) => compileExpression(p, nextDepth));
      return (scope) => cParts.every((fn) => Boolean(fn(scope)));
    }
    for (const operator of [" === ", " !== "]) if (includesTopLevel2(trimmed, operator)) {
      const [left, right] = splitTopLevel2(trimmed, operator);
      const cL = compileExpression(left, nextDepth);
      const cR = compileExpression(right, nextDepth);
      return (scope) => strictEqual(cL(scope), cR(scope)) === (operator === " === ");
    }
    if (includesTopLevel2(trimmed, " != ")) {
      const [left, right] = splitTopLevel2(trimmed, " != ");
      const cL = compileExpression(left, nextDepth);
      const cR = compileExpression(right, nextDepth);
      return (scope) => valueToString2(cL(scope)) !== valueToString2(cR(scope));
    }
    if (includesTopLevel2(trimmed, " == ")) {
      const [left, right] = splitTopLevel2(trimmed, " == ");
      const cL = compileExpression(left, nextDepth);
      const cR = compileExpression(right, nextDepth);
      return (scope) => valueToString2(cL(scope)) === valueToString2(cR(scope));
    }
    if (includesTopLevel2(trimmed, " >= ")) {
      const [left, right] = splitTopLevel2(trimmed, " >= ");
      const cL = compileExpression(left, nextDepth);
      const cR = compileExpression(right, nextDepth);
      return (scope) => cL(scope) >= cR(scope);
    }
    if (includesTopLevel2(trimmed, " <= ")) {
      const [left, right] = splitTopLevel2(trimmed, " <= ");
      const cL = compileExpression(left, nextDepth);
      const cR = compileExpression(right, nextDepth);
      return (scope) => cL(scope) <= cR(scope);
    }
    if (includesTopLevel2(trimmed, " > ")) {
      const [left, right] = splitTopLevel2(trimmed, " > ");
      const cL = compileExpression(left, nextDepth);
      const cR = compileExpression(right, nextDepth);
      return (scope) => cL(scope) > cR(scope);
    }
    if (includesTopLevel2(trimmed, " < ")) {
      const [left, right] = splitTopLevel2(trimmed, " < ");
      const cL = compileExpression(left, nextDepth);
      const cR = compileExpression(right, nextDepth);
      return (scope) => cL(scope) < cR(scope);
    }
    if (includesTopLevel2(trimmed, " + ")) {
      const cParts = splitTopLevel2(trimmed, " + ").map((p) => compileExpression(p, nextDepth));
      return (scope) => cParts.reduce((acc, fn, index2) => {
        const value = fn(scope);
        if (index2 === 0) return value;
        if (typeof acc === "number" && typeof value === "number") return acc + value;
        return `${valueToString2(acc)}${valueToString2(value)}`;
      }, void 0);
    }
    if (includesTopLevel2(trimmed, " - ")) {
      const parts = splitTopLevel2(trimmed, " - ");
      const cFirst = compileExpression(parts[0], nextDepth);
      const cRest = parts.slice(1).map((p) => compileExpression(p, nextDepth));
      return (scope) => {
        const first = Number(cFirst(scope));
        return cRest.reduce((acc, fn) => acc - Number(fn(scope)), first);
      };
    }
    if (includesTopLevel2(trimmed, " * ")) {
      const cParts = splitTopLevel2(trimmed, " * ").map((p) => compileExpression(p, nextDepth));
      return (scope) => cParts.reduce((acc, fn, idx) => {
        const val = Number(fn(scope));
        return idx === 0 ? val : acc * val;
      }, 1);
    }
    if (includesTopLevel2(trimmed, " / ")) {
      const parts = splitTopLevel2(trimmed, " / ");
      const cFirst = compileExpression(parts[0], nextDepth);
      const cRest = parts.slice(1).map((p) => compileExpression(p, nextDepth));
      return (scope) => {
        const first = Number(cFirst(scope));
        return cRest.reduce((acc, fn) => acc / Number(fn(scope)), first);
      };
    }
    if (includesTopLevel2(trimmed, " % ")) {
      const parts = splitTopLevel2(trimmed, " % ");
      const cFirst = compileExpression(parts[0], nextDepth);
      const cRest = parts.slice(1).map((p) => compileExpression(p, nextDepth));
      return (scope) => {
        const first = Number(cFirst(scope));
        return cRest.reduce((acc, fn) => acc % Number(fn(scope)), first);
      };
    }
    if (trimmed.startsWith("swap ")) {
      const tokens2 = trimmed.split(/\s+/);
      const cCurr = compileExpression(tokens2[1], nextDepth);
      const cL = compileExpression(tokens2[2], nextDepth);
      const cR = compileExpression(tokens2[3], nextDepth);
      return (scope) => {
        const current = valueToString2(cCurr(scope));
        const left = valueToString2(cL(scope));
        const right = valueToString2(cR(scope));
        return current === left ? right : left;
      };
    }
    if (trimmed.startsWith("full ")) {
      const cColl = compileExpression(trimmed.slice(5), nextDepth);
      return (scope) => {
        const collection = cColl(scope);
        return Array.isArray(collection) && collection.every((item) => valueToString2(item) !== "");
      };
    }
    if (includesTopLevel2(trimmed, " & ")) {
      const [left, right] = splitTopLevel2(trimmed, " & ");
      const cL = compileExpression(left, nextDepth);
      const cR = compileExpression(right, nextDepth);
      return (scope) => cL(scope) & cR(scope);
    }
    if (trimmed.startsWith("-") && !trimmed.startsWith("--")) {
      const operand = trimmed.slice(1).trim();
      if (operand) {
        const cOp = compileExpression(operand, nextDepth);
        return (scope) => {
          const val = cOp(scope);
          if (typeof val === "number") return -val;
          const num = Number(val);
          if (!Number.isNaN(num)) return -num;
          return void 0;
        };
      }
    }
    return compileResolveValue(trimmed);
  }
  function evaluateExpression2(expr, scope, depth) {
    if ((depth || 0) > MAX_DEPTH2) return void 0;
    const trimmed = String(expr || "").trim();
    if (!trimmed) return void 0;
    const context = currentContext();
    let contextId = 0;
    if (context) {
      contextId = helperContextIds.get(context.helperDefinitions) ?? 0;
      if (!contextId) {
        contextId = nextHelperContextId++;
        helperContextIds.set(context.helperDefinitions, contextId);
      }
    }
    const cacheKey = `${contextId}:${context?.logicOwner ?? ""}\0${trimmed}`;
    let compiled = exprCache.get(cacheKey);
    if (!compiled) {
      compiled = compileExpression(trimmed, depth || 0);
      if (exprCache.size >= MAX_CACHE_SIZE) {
        exprCache.clear();
      }
      exprCache.set(cacheKey, compiled);
    }
    return compiled(scope);
  }

  // src/logic.ts
  function serializeWatched(val) {
    if (val === void 0) return "undefined";
    if (val === null) return "null";
    const t = typeof val;
    if (t === "string" || t === "number" || t === "boolean") return `${t}:${String(val)}`;
    try {
      return JSON.stringify(val);
    } catch {
      return String(val);
    }
  }
  function readWatchedValue(key2) {
    const context = ctx();
    if (Object.prototype.hasOwnProperty.call(context.app.state, key2)) {
      return context.app.state[key2];
    }
    return context.app.derived[key2];
  }
  function snapshotWatchers() {
    const context = ctx();
    const watchers = context.watcherDefinitions;
    if (!watchers || watchers.length === 0) return;
    if (!context.watcherSnapshots) context.watcherSnapshots = /* @__PURE__ */ new Map();
    for (const w of watchers) {
      for (const target of w.targets) {
        context.watcherSnapshots.set(target, serializeWatched(readWatchedValue(target)));
      }
    }
  }
  function flushWatchers() {
    const context = ctx();
    const watchers = context.watcherDefinitions;
    if (!watchers || watchers.length === 0 || context.runningWatchers) return;
    if (!context.watcherSnapshots) {
      snapshotWatchers();
      return;
    }
    const triggered = [];
    const nextVals = /* @__PURE__ */ new Map();
    for (const w of watchers) {
      let changed = false;
      for (const target of w.targets) {
        let cur = nextVals.get(target);
        if (cur === void 0) {
          cur = serializeWatched(readWatchedValue(target));
          nextVals.set(target, cur);
        }
        const prev = context.watcherSnapshots.get(target);
        if (prev !== cur) changed = true;
      }
      if (changed) triggered.push(w);
    }
    for (const [k, v] of nextVals) {
      context.watcherSnapshots.set(k, v);
    }
    if (triggered.length === 0) return;
    context.runningWatchers = true;
    const prevOwner = context.logicOwner;
    const prevState = context.logicState;
    context.logicOwner = void 0;
    context.logicState = void 0;
    try {
      for (const w of triggered) {
        executeSteps2(w.steps || [], {});
      }
    } finally {
      context.logicOwner = prevOwner;
      context.logicState = prevState;
      context.runningWatchers = false;
    }
  }
  function createLogicApp(render) {
    return {
      state: {},
      derived: {},
      playSound,
      playMusic,
      stopMusic,
      pauseMusic,
      resumeMusic,
      computeDerived() {
        const context = ctx();
        const ver = context.stateVersion || 0;
        if (context.computedVersion !== void 0 && context.computedVersion === ver) {
          return;
        }
        context.computedVersion = ver;
        const baseScope = buildScope({});
        for (const [name2, def] of Object.entries(
          context.derivedDefinitions
        )) {
          const sourceValue = resolveValue2(def.source, baseScope);
          const sourceKey = valueToString2(sourceValue);
          let resolved = void 0;
          for (const currentCase of def.cases || []) {
            const matcher = normalizeLiteral2(currentCase.matcher);
            if (matcher === "_" || matcher === sourceKey) {
              resolved = evaluateExpression2(
                currentCase.value,
                buildScope({})
              );
              break;
            }
          }
          this.derived[name2] = resolved;
        }
        for (const comp of context.computedDefinitions || []) {
          try {
            this.derived[comp.name] = evaluateExpression2(comp.expression, buildScope({}));
          } catch {
            this.derived[comp.name] = void 0;
          }
        }
      },
      render,
      invokeAction(name2, args, locals) {
        const context = ctx();
        name2 = callableName(name2, "action");
        let def = context.actionDefinitions[name2];
        let receiver;
        if (def?.scope?.startsWith("@") && def.scope === context.logicOwner) receiver = context.logicState;
        if (!def && name2.includes(".")) {
          const dot = name2.lastIndexOf(".");
          const value = evaluateExpression2(name2.slice(0, dot), buildScope(locals || {}));
          if (value && typeof value === "object" && !Array.isArray(value)) {
            receiver = value;
            const type = receiver.__type;
            if (typeof type === "string") def = context.actionDefinitions[`${type}.${name2.slice(dot + 1)}`];
          }
        }
        if (!def) {
          if (name2.includes(".") || context.logicOwner) throw new Error(`Unknown Rune-Web action: ${name2}`);
          if (typeof window !== "undefined" && typeof window[name2] === "function") {
            window[name2](...args);
          }
          return;
        }
        const scopedLocals = def.scope ? {} : Object.assign({}, locals);
        if (receiver) scopedLocals.self = receiver;
        (def.params || []).forEach((param, index2) => {
          scopedLocals[param] = args[index2];
        });
        const depth = context.actionDepth || 0;
        const previousGuppieAction = context.guppieAction;
        context.guppieAction = name2;
        if (depth === 0 && context.watcherDefinitions && context.watcherDefinitions.length > 0 && !context.watcherSnapshots) {
          snapshotWatchers();
        }
        context.actionDepth = depth + 1;
        try {
          inLogicScope(name2, def, receiver, () => {
            const compiled = !receiver && !def.scope ? context.compiledActions?.[name2] : void 0;
            if (compiled) {
              const rt = {
                D: this.derived,
                f: coreFunctions,
                eq: (a, b) => a === b || (a == null ? b == null : b != null && String(a) === String(b)),
                seq: strictEqual,
                call: (actionName, callArgs) => this.invokeAction(actionName, callArgs),
                sPlay: (s) => playSound(String(s)),
                mPlay: (m) => playMusic(String(m)),
                mStop: () => stopMusic(),
                p: {
                  loaded: (n) => partitionManager().isLoaded(String(n)),
                  loading: (n) => partitionManager().isLoading(String(n)),
                  status: (n) => partitionManager().status(String(n)),
                  error: (n) => partitionManager().error(String(n)),
                  label: (n) => partitionManager().label(String(n)),
                  list: () => partitionManager().list(),
                  active: () => partitionManager().active(),
                  data: (n) => partitionManager().data(String(n))
                },
                v: () => {
                  context.stateVersion = (context.stateVersion || 0) + 1;
                }
              };
              compiled(this.state, scopedLocals, rt);
            } else {
              executeSteps2(def.steps || [], scopedLocals);
            }
          });
        } finally {
          context.actionDepth = depth;
          context.guppieAction = previousGuppieAction;
        }
        if (depth === 0) {
          this.computeDerived();
          flushWatchers();
        }
      }
    };
  }

  // src/pixel3d/grid.ts
  var shade2 = (c, f) => (4278190080 | Math.floor((c & 255) * f) | Math.floor((c >>> 8 & 255) * f) << 8 | Math.floor((c >>> 16 & 255) * f) << 16) >>> 0;
  var pack = (c) => (4278190080 | (c & 255) << 16 | c & 65280 | c >>> 16 & 255) >>> 0;
  function sample(surface, u, v) {
    if (typeof surface === "number") return (surface | 4278190080) >>> 0;
    const x = Math.floor(u * surface.width) & surface.width - 1;
    const y = Math.floor(v * surface.height) & surface.height - 1;
    return surface.pixels[y * surface.width + x];
  }
  function renderGrid(map, camera, textures, overrides, things, sprites, fov, width, height, buffer, depth, time) {
    const eye = camera.height ?? 0.5, pitch = (camera.pitch ?? 0) * Math.PI / 180;
    if (![camera.x, camera.y, camera.angle, eye, pitch].every(Number.isFinite) || eye <= 0 || Math.abs(pitch) > 85 * Math.PI / 180) {
      throw new Error("Grid camera must be finite, above the floor, with pitch between -85 and 85 degrees");
    }
    const angle = camera.angle * Math.PI / 180, dx = Math.cos(angle), dy = Math.sin(angle);
    const cp = Math.cos(pitch), sp = Math.sin(pitch), scale = Math.tan(fov * Math.PI / 360);
    const top = map.ceilingHeight ?? 1;
    const tiles = new Map(overrides.map((o) => [o.y * map.width + o.x, o.texture]));
    const billboards = things.filter((t) => t.sprite && !t.model && t.visible !== false);
    for (let y = 0; y < height; y++) {
      const v = ((height >> 1) - y - 0.5) / height;
      const rz = sp + cp * v;
      const plane = map.sky?.below === void 0 && rz < -1e-10 ? -eye / rz : !map.sky && rz > 1e-10 ? (top - eye) / rz : Infinity;
      const altitude = rz < 0 ? Math.max(-1, rz) : Math.min(1, rz * 2);
      for (let x = 0; x < width; x++) {
        const u = (2 * x / width - 1) * scale;
        const rx = dx * (cp - sp * v) - dy * u, ry = dy * (cp - sp * v) + dx * u;
        let hit = Infinity;
        let color = sample(map.ceiling, 0, 0);
        if (plane > 0 && Number.isFinite(plane)) {
          hit = plane;
          color = sample(rz < 0 ? map.floor : map.ceiling, camera.x + rx * hit, camera.y + ry * hit);
        }
        let mx = Math.floor(camera.x), my = Math.floor(camera.y), enter = 0, side = 2;
        const sx = rx < 0 ? -1 : 1, sy = ry < 0 ? -1 : 1;
        const tx = Math.abs(1 / rx), ty = Math.abs(1 / ry);
        let nextX = rx === 0 ? Infinity : (rx < 0 ? camera.x - mx : mx + 1 - camera.x) * tx;
        let nextY = ry === 0 ? Infinity : (ry < 0 ? camera.y - my : my + 1 - camera.y) * ty;
        for (let steps = 0; steps < map.width + map.height + 4 && enter < hit; steps++) {
          if (mx < 0 || my < 0 || mx >= map.width || my >= map.height) break;
          const cell = my * map.width + mx, wall = map.grid[cell];
          const exit = Math.min(nextX, nextY);
          if (wall > 0) {
            const a = rz === 0 ? -Infinity : (0 - eye) / rz;
            const b = rz === 0 ? Infinity : (top - eye) / rz;
            const near = Math.max(enter, Math.min(a, b), 1e-4);
            const far = Math.min(exit, Math.max(a, b));
            if ((rz !== 0 || eye <= top) && near <= far && near < hit) {
              hit = near;
              const hx = camera.x + rx * hit, hy = camera.y + ry * hit, hz = eye + rz * hit;
              const face = near > enter + 1e-8 ? 2 : side;
              const tex = textures[tiles.get(cell) ?? wall - 1];
              color = tex ? shade2(sample(tex, face === 0 ? hy : hx, face === 2 ? hy : 1 - hz), face === 2 ? 1 : face === 0 ? 1 : 0.75) : 4281545523;
              break;
            }
          }
          if (nextX < nextY) {
            enter = nextX;
            nextX += tx;
            mx += sx;
            side = 0;
          } else {
            enter = nextY;
            nextY += ty;
            my += sy;
            side = 1;
          }
        }
        if (!Number.isFinite(hit) && map.sky) {
          color = skyPixel(map.sky, Math.atan2(ry, rx), altitude, time);
        }
        for (const thing of billboards) {
          const sprite = sprites[thing.sprite];
          if (!sprite) continue;
          const forward = (thing.x - camera.x) * dx + (thing.y - camera.y) * dy;
          const t = forward / (rx * dx + ry * dy);
          if (t <= 1e-3 || t >= hit) continue;
          const size = thing.scale ?? 1;
          const across = (camera.x + rx * t - thing.x) * -dy + (camera.y + ry * t - thing.y) * dx;
          const su = across / (size * sprite.width / sprite.height) + 0.5;
          const sv = 1 - (eye + rz * t - (thing.z ?? 0)) / size;
          if (su < 0 || su >= 1 || sv < 0 || sv >= 1) continue;
          const c = sprite.colors[sprite.pixels[Math.floor(sv * sprite.height) * sprite.width + Math.floor(su * sprite.width)]];
          if (c !== null && c !== void 0) {
            color = pack(c);
            hit = t;
          }
        }
        const index2 = y * width + x;
        buffer[index2] = color;
        depth[index2] = hit;
      }
    }
  }

  // src/pixel3d/on_screen_keyboard.ts
  var rows = [
    [..."QWERTYUIOP"],
    [..."ASDFGHJKL"],
    [..."ZXCVBNM"],
    [..."1234567890", "-", "'"],
    ["SHIFT", "SPACE", "DELETE", "CANCEL", "SAVE"]
  ];
  var keys = rows.flat();
  function validateKeyboard(value) {
    if (!value || typeof value.title !== "string" || typeof value.value !== "string" || !Number.isInteger(value.maxLength) || value.maxLength < 1 || value.maxLength > 128 || value.value.length > value.maxLength || !["submitAction", "cancelAction"].every((k) => typeof Reflect.get(value, k) === "string" && Reflect.get(value, k).length > 0) || value.changeAction !== void 0 && (typeof value.changeAction !== "string" || !value.changeAction) || value.width !== void 0 && (!Number.isInteger(value.width) || value.width < 240 || value.width > 640) || value.keyHeight !== void 0 && (!Number.isInteger(value.keyHeight) || value.keyHeight < 18 || value.keyHeight > 48) || value.gap !== void 0 && (!Number.isInteger(value.gap) || value.gap < 1 || value.gap > 12) || value.textScale !== void 0 && value.textScale !== 1 && value.textScale !== 2) {
      throw new Error("Pixel-3d keyboard needs text, bounded sizing, maxLength (1-128), and submit/cancel actions");
    }
  }
  var OnScreenKeyboard = class {
    constructor() {
      this.value = "";
      this.focus = 0;
      this.uppercase = false;
      this.pressed = /* @__PURE__ */ new Set();
      this.pads = /* @__PURE__ */ new Set();
    }
    seedController(held) {
      this.pads = new Set(held);
    }
    sync(config) {
      if (!config) {
        this.config = void 0;
        this.previousValue = void 0;
        this.pressed.clear();
        this.pads.clear();
        return;
      }
      if (!this.config || this.previousValue !== config.value) {
        this.value = config.value;
        if (!this.config) {
          this.focus = 0;
          this.uppercase = false;
          this.pressed.clear();
        }
      }
      this.config = config;
      this.previousValue = config.value;
    }
    move(dx, dy) {
      let start = 0, row = 0;
      while (this.focus >= start + rows[row].length) {
        start += rows[row].length;
        row++;
      }
      const col = this.focus - start;
      if (dx) this.focus = start + (col + dx + rows[row].length) % rows[row].length;
      if (dy) {
        const next2 = (row + dy + rows.length) % rows.length;
        this.focus = rows.slice(0, next2).reduce((n, r) => n + r.length, 0) + Math.min(rows[next2].length - 1, Math.round(col * (rows[next2].length - 1) / Math.max(1, rows[row].length - 1)));
      }
    }
    activate(key2, invoke) {
      const config = this.config;
      if (!config) return;
      if (!keys.includes(key2)) throw new Error(`Unknown on-screen keyboard key: ${key2}`);
      if (key2 === "SAVE") {
        invoke(config.submitAction, [{ name: this.value }]);
        return;
      }
      if (key2 === "CANCEL") {
        invoke(config.cancelAction, []);
        return;
      }
      if (key2 === "SHIFT") {
        this.uppercase = !this.uppercase;
        return;
      }
      if (key2 === "DELETE") this.value = Array.from(this.value).slice(0, -1).join("");
      else {
        const text = key2 === "SPACE" ? " " : this.uppercase ? key2.toUpperCase() : key2.toLowerCase();
        if (this.value.length + text.length <= config.maxLength) this.value += text;
      }
      if (config.changeAction) invoke(config.changeAction, [{ name: this.value }]);
    }
    physical(key2, down, repeat, invoke) {
      if (!this.config) return false;
      const label = key2 === " " ? "SPACE" : key2 === "Backspace" || key2 === "Delete" ? "DELETE" : key2 === "Enter" ? "SAVE" : key2 === "Escape" ? "CANCEL" : key2 === "Shift" ? "SHIFT" : key2.toUpperCase();
      if (!down) {
        this.pressed.delete(label);
        return true;
      }
      this.pressed.add(label);
      if (key2.startsWith("Arrow")) {
        this.move(key2 === "ArrowLeft" ? -1 : key2 === "ArrowRight" ? 1 : 0, key2 === "ArrowUp" ? -1 : key2 === "ArrowDown" ? 1 : 0);
      } else if (key2 === "Enter") {
        if (!repeat) this.activate("SAVE", invoke);
      } else if (key2 === "Escape") {
        if (!repeat) this.activate("CANCEL", invoke);
      } else if (key2 === "Backspace" || key2 === "Delete") this.activate("DELETE", invoke);
      else if (key2.length === 1 && /^[a-zA-Z0-9 '\-]$/.test(key2)) {
        if (this.value.length < this.config.maxLength) {
          this.value += key2;
          if (this.config.changeAction) invoke(this.config.changeAction, [{ name: this.value }]);
        }
      }
      return true;
    }
    controller(pads, invoke) {
      const held = /* @__PURE__ */ new Set();
      for (const pad of pads) {
        if (!pad) continue;
        const buttons = [12, 13, 14, 15, 0, 1];
        for (const button of buttons) {
          if ((pad.buttons[button]?.value ?? 0) <= 0.5) continue;
          const id = `${pad.index}:${button}`;
          held.add(id);
          if (this.pads.has(id)) continue;
          if (button === 0) this.activate(keys[this.focus], invoke);
          else if (button === 1) this.activate("CANCEL", invoke);
          else this.move(button === 14 ? -1 : button === 15 ? 1 : 0, button === 12 ? -1 : button === 13 ? 1 : 0);
        }
        for (const [axis, negative, positive] of [[0, "left", "right"], [1, "up", "down"]]) {
          const value = pad.axes[axis] ?? 0;
          if (Math.abs(value) < 0.6) continue;
          const id = `${pad.index}:${value < 0 ? negative : positive}`;
          held.add(id);
          if (!this.pads.has(id)) this.move(axis === 0 ? Math.sign(value) : 0, axis === 1 ? Math.sign(value) : 0);
        }
      }
      this.pads = held;
    }
    render(canvas, theme) {
      if (!this.config) return;
      const c = this.config, layout = keyboardLayout(c, canvas.width, canvas.height);
      const bg = theme?.background ?? 860723, ink = theme?.text ?? 15858679;
      roundedRect(canvas, layout.x, layout.y, layout.width, layout.height, theme?.radius ?? 6, bg);
      canvas.rect(layout.x, layout.y, layout.width, 2, theme?.accent ?? 8185036);
      canvas.text(c.title.slice(0, Math.floor((layout.width - 72) / 8)), layout.x + 10, layout.y + 10, ink, 2);
      canvas.text(`${this.value.length}/${c.maxLength}`, layout.x + layout.width - 48, layout.y + 12, theme?.muted ?? 10665415);
      canvas.rect(layout.x + 10, layout.y + 28, layout.width - 20, 21, theme?.surface ?? 1587530);
      canvas.text((this.value || "_").slice(-Math.floor((layout.width - 32) / 8)), layout.x + 16, layout.y + 35, ink, 2);
      layout.cells.forEach((cell) => {
        const focused = cell.index === this.focus, pressed = this.pressed.has(cell.key);
        roundedRect(canvas, cell.x, cell.y, cell.w, cell.h, theme?.radius ?? 6, focused ? theme?.focus ?? 12845032 : theme?.border ?? 3560808);
        roundedRect(
          canvas,
          cell.x + 2,
          cell.y + 2,
          cell.w - 4,
          cell.h - 4,
          Math.max(0, (theme?.radius ?? 6) - 2),
          pressed ? theme?.accent ?? 8185036 : focused ? theme?.selected ?? 2512741 : theme?.surface ?? 1587530
        );
        const label = cell.key === "'" ? cell.w >= 20 ? "APOS" : "AP" : cell.key.length === 1 && !this.uppercase && !this.pressed.has("SHIFT") ? cell.key.toLowerCase() : cell.key;
        const scale = Math.min(c.textScale ?? 1, Math.floor((cell.w - 4) / (label.length * 4)) >= 2 ? 2 : 1);
        canvas.text(
          label,
          cell.x + Math.floor((cell.w - label.length * 4 * scale) / 2),
          cell.y + Math.floor((cell.h - 5 * scale) / 2),
          pressed ? bg : ink,
          scale
        );
      });
      canvas.text("D-PAD MOVE / A SELECT / B CANCEL", layout.x + 10, layout.y + layout.height - 12, theme?.muted ?? 10665415);
    }
    hits(width, height) {
      return this.config ? keyboardLayout(this.config, width, height).cells.map((cell) => ({
        x: cell.x,
        y: cell.y,
        w: cell.w,
        h: cell.h,
        action: "host.keyboard",
        args: [cell.key]
      })) : [];
    }
  };
  function keyboardLayout(config, W, H) {
    const width = Math.min(config.width ?? 480, W - 16), gap = config.gap ?? 4;
    const keyHeight = Math.max(12, Math.min(config.keyHeight ?? 28, Math.floor((H - 90 - gap * 4) / 5)));
    const height = 76 + keyHeight * 5 + gap * 4;
    const x = Math.floor((W - width) / 2), y = Math.max(8, H - height - 8);
    let index2 = 0;
    const cells = rows.flatMap((row, r) => {
      const w = Math.floor((width - 20 - gap * (row.length - 1)) / row.length);
      return row.map((key2) => ({ key: key2, index: index2++, x: x + 10 + row.indexOf(key2) * (w + gap), y: y + 56 + r * (keyHeight + gap), w, h: keyHeight }));
    });
    return { x, y, width, height, cells };
  }

  // src/pixel3d/hud.ts
  function validateHud(value, sprites = {}) {
    if (!value || typeof value !== "object") throw new Error("Pixel-3d ui must be a HUD object");
    const hud = value;
    if ((hud.keyboard || hud.buttons || hud.callout) && hud.style !== "floating") throw new Error("Pixel-3d keyboard, buttons and callouts require a floating HUD");
    if (hud.keyboard !== void 0) validateKeyboard(hud.keyboard);
    if (hud.buttons !== void 0 && (!Array.isArray(hud.buttons) || hud.buttons.length > 8 || hud.buttons.some((b) => !b || !["menu", "feed", "fish", "sound", "flower", "critter"].includes(b.icon) || !["top-right", "bottom-left"].includes(b.anchor) || typeof b.label !== "string" || !b.label || typeof b.action !== "string" || !b.action || b.offset !== void 0 && (!Number.isInteger(b.offset) || b.offset < 0 || b.offset > 640) || b.size !== void 0 && (!Number.isInteger(b.size) || b.size < 24 || b.size > 64) || b.disabled !== void 0 && typeof b.disabled !== "boolean" || b.selected !== void 0 && typeof b.selected !== "boolean"))) throw new Error("Pixel-3d HUD buttons need valid icons, anchors, actions and bounded sizes");
    if (hud.callout !== void 0) {
      const c = hud.callout;
      if (!c || typeof c.title !== "string" || !Array.isArray(c.lines) || c.lines.length > 6 || !c.lines.every((line) => typeof line === "string") || !c.target || ![c.target.x, c.target.y, c.target.z].every(Number.isFinite) || c.screen !== void 0 && (!c.screen || ![c.screen.x, c.screen.y].every(Number.isFinite)) || c.dismissAction !== void 0 && (typeof c.dismissAction !== "string" || !c.dismissAction) || c.width !== void 0 && (!Number.isInteger(c.width) || c.width < 140 || c.width > 400) || !Array.isArray(c.actions) || c.actions.length > 3 || !c.actions.every((a) => a && typeof a.label === "string" && typeof a.action === "string" && a.action)) {
        throw new Error("Pixel-3d HUD callout needs a world target, text and up to three actions");
      }
    }
    if (hud.theme !== void 0) {
      const theme = hud.theme;
      if (!theme || typeof theme !== "object" || Array.isArray(theme) || Object.entries(theme).some(([key2, color]) => key2 === "radius" ? !Number.isInteger(color) || color < 0 || color > 12 : !["background", "surface", "selected", "border", "text", "muted", "accent", "focus"].includes(key2) || !Number.isInteger(color) || color < 0 || color > 16777215)) {
        throw new Error("HUD theme needs RGB integer colors and an optional radius from 0 to 12");
      }
    }
    if (hud.cinema) {
      const c = hud.cinema;
      if (!Array.isArray(c.lines) || c.lines.length > 64 || !c.lines.every((line) => typeof line === "string" && line.length <= 80) || !Number.isFinite(c.offset) || Math.abs(c.offset) > 1e4 || ![1, 2].includes(c.scale ?? 2) || !Number.isFinite(c.top ?? 0.55) || !Number.isFinite(c.bottom ?? 0.94) || (c.top ?? 0.55) < 0 || (c.bottom ?? 0.94) > 1 || (c.top ?? 0.55) >= (c.bottom ?? 0.94) || !Number.isFinite(c.spacing ?? 18) || (c.spacing ?? 18) < 12 || (c.spacing ?? 18) > 48 || !Number.isFinite(c.fade ?? 0) || (c.fade ?? 0) < 0 || (c.fade ?? 0) > 1) throw new Error("HUD cinema needs bounded text, scroll offset, viewport, scale and fade");
    }
    if (hud.damageDirection !== void 0 && ![-1, 0, 1].includes(hud.damageDirection)) throw new Error("HUD damageDirection must be -1, 0 or 1");
    if (hud.map !== void 0) {
      const map = hud.map;
      if (!map || typeof map.current !== "string" || typeof map.expanded !== "boolean" || !Array.isArray(map.nodes) || map.nodes.length > 24 || !Array.isArray(map.links) || map.links.length > 48 || !map.nodes.every((n) => n && typeof n.id === "string" && typeof n.label === "string" && Number.isFinite(n.x) && n.x >= 0 && n.x <= 100 && Number.isFinite(n.y) && n.y >= 0 && n.y <= 100 && typeof n.visited === "boolean" && typeof n.locked === "boolean") || new Set(map.nodes.map((n) => n.id)).size !== map.nodes.length || !map.nodes.some((n) => n.id === map.current) || !map.links.every((l) => l && (l.shortcut === void 0 || typeof l.shortcut === "boolean") && map.nodes.some((n) => n.id === l.from) && map.nodes.some((n) => n.id === l.to))) throw new Error("HUD map needs unique positioned nodes, valid links and a current room");
    }
    if (hud.style !== void 0 && hud.style !== "floating") throw new Error("Pixel-3d ui style must be floating");
    if (hud.reticle !== void 0 && typeof hud.reticle !== "boolean") throw new Error("HUD reticle must be a boolean");
    if (hud.countdown !== void 0 && (hud.style !== "floating" || !Number.isFinite(hud.countdown) || hud.countdown < 0 || hud.countdown > 3599)) {
      throw new Error("Pixel-3d countdown needs floating HUD style and seconds from 0 to 3599");
    }
    if (hud.heading !== void 0 && typeof hud.heading !== "string") throw new Error("Pixel-3d ui heading must be a string");
    if (hud.textScale !== void 0 && hud.textScale !== 1 && hud.textScale !== 2) {
      throw new Error("Pixel-3d ui textScale must be 1 or 2");
    }
    if (!Array.isArray(hud.meters) || hud.meters.length > 3 || !hud.meters.every((m) => m && typeof m.label === "string" && Number.isFinite(m.value) && Number.isFinite(m.max) && m.max > 0 && Number.isInteger(m.color) && m.color >= 0 && m.color <= 16777215 && (m.showValue === void 0 || typeof m.showValue === "boolean") && (m.display === void 0 || ["counter", "pips", "bar"].includes(m.display)) && (m.display !== "pips" || Number.isInteger(m.max) && m.max <= 16 && m.icon !== void 0 && m.emptyIcon !== void 0)) || !["objective", "detail", "prompt", "notice"].every((k) => typeof Reflect.get(hud, k) === "string")) {
      throw new Error("Pixel-3d ui needs up to three valid meters and objective/detail/prompt/notice strings");
    }
    for (const name2 of [hud.noticeIcon, ...hud.meters.flatMap((m) => [m.icon, m.emptyIcon])]) {
      if (name2 === void 0) continue;
      if (typeof name2 !== "string" || !name2 || !Object.prototype.hasOwnProperty.call(sprites, name2)) {
        throw new Error(`Pixel-3d ui references unknown sprite: ${String(name2)}`);
      }
    }
    if (hud.panel !== null) {
      const p = hud.panel;
      if (!p || !["title", "body", "footer"].every((k) => typeof Reflect.get(p, k) === "string") || !Array.isArray(p.choices) || p.choices.length > 5 || !p.choices.every((c) => typeof c === "string") || !Number.isInteger(p.selected) || p.selected < 0 || p.selected >= Math.max(1, p.choices.length)) {
        throw new Error("Pixel-3d ui panel needs title/body/footer, up to five choices, and a valid selected index");
      }
    }
    if (hud.grid !== void 0) {
      const g = hud.grid;
      if (!g || g.layout !== void 0 && g.layout !== "sidebar" || !Number.isInteger(g.columns) || g.columns < 1 || g.columns > 8 || !Array.isArray(g.items) || g.items.length > 24 || g.layout === "sidebar" && (g.columns !== 1 || g.items.length > 10) || g.textScale !== void 0 && g.textScale !== 1 && g.textScale !== 2 || g.closeOnActivate !== void 0 && (typeof g.closeOnActivate !== "boolean" || g.layout !== "sidebar" || g.closeOnActivate && !g.dismissAction) || Object.entries({ width: g.width, rowHeight: g.rowHeight, gap: g.gap, padding: g.padding }).some(([key2, n]) => n !== void 0 && (!Number.isInteger(n) || n < (key2 === "gap" ? 0 : key2 === "padding" ? 4 : key2 === "width" ? 120 : 18) || n > (key2 === "width" ? 640 : key2 === "rowHeight" ? 64 : 24))) || ["subtitle", "dismissAction", "moveAction"].some((key2) => {
        const entry = Reflect.get(g, key2);
        return entry !== void 0 && (typeof entry !== "string" || key2 !== "subtitle" && !entry);
      }) || (g.dismissAction !== void 0 || g.moveAction !== void 0) && g.layout !== "sidebar" || !g.items.every((it) => it && typeof it.label === "string")) {
        throw new Error("Pixel-3d ui grid needs columns (1-8) and up to 24 labeled items");
      }
    }
    if (hud.slots !== void 0) {
      if (!Array.isArray(hud.slots) || hud.slots.length > 12 || !hud.slots.every((s) => s && typeof s.label === "string" && Number.isInteger(s.color) && s.color >= 0 && s.color <= 16777215)) {
        throw new Error("Pixel-3d ui slots needs up to 12 slots with label and color");
      }
    }
    if (hud.wheel !== void 0 && hud.wheel !== null) {
      const w = hud.wheel;
      if (!w || !Array.isArray(w.items) || w.items.length > 12 || !w.items.every((it) => it && typeof it.label === "string" && Number.isInteger(it.color) && it.color >= 0 && it.color <= 16777215)) {
        throw new Error("Pixel-3d ui wheel needs up to 12 items with label and color");
      }
    }
    return hud;
  }
  function wrapText(text, columns) {
    if (!Number.isInteger(columns) || columns < 1) throw new Error("HUD wrap columns must be a positive integer");
    const lines = [];
    for (const paragraph of text.split("|")) {
      let line = "";
      for (const word of paragraph.trim().split(/\s+/)) {
        if (line && line.length + word.length + 1 > columns) {
          lines.push(line);
          line = "";
        }
        let rest = word;
        while (rest.length > columns) {
          if (line) {
            lines.push(line);
            line = "";
          }
          lines.push(rest.slice(0, columns));
          rest = rest.slice(columns);
        }
        line += (line ? " " : "") + rest;
      }
      if (line) lines.push(line);
    }
    return lines;
  }
  function floatingPanelLayout(width, height, ui, status, top) {
    const p = ui.panel;
    const maxWidth = status === "title" ? 320 : status === "playing" ? 360 : width - 48;
    const bw = Math.min(width - 32, Math.max(180, maxWidth));
    const panelColumns = Math.max(1, Math.floor((bw - 20) / 4));
    const body = wrapText(p.body, panelColumns).slice(0, 4);
    const bh = 38 + body.length * 9 + p.choices.length * 13;
    const bx = Math.floor((width - bw) / 2);
    const y = status === "title" ? Math.max(top + 28, height - bh - 28) : p.choices.length <= 1 ? Math.max(top + 8, Math.floor(height * 0.16)) : Math.max(top + 28, Math.floor((height - bh - 12) / 2));
    return { panelColumns, body, bh, bw, bx, y };
  }
  function renderFloatingHud(canvas, ui, status, paused, sprites) {
    const W = canvas.width, H = canvas.height, ink = ui.theme?.background ?? 1518397, gold = ui.theme?.accent ?? 16767621;
    const text = (value, x, y, color = ui.theme?.text ?? 16777215, scale = 1) => {
      for (const [dx, dy] of [[-1, 0], [1, 0], [0, -1], [0, 1]]) canvas.text(value, x + dx, y + dy, ink, scale);
      canvas.text(value, x, y, color, scale);
    };
    const asset = (name2) => {
      if (!Object.prototype.hasOwnProperty.call(sprites, name2)) throw new Error(`Pixel-3d ui references unknown sprite: ${name2}`);
      return sprites[name2];
    };
    const icon = (name2, x, y, scale = 2) => {
      const sprite = asset(name2);
      for (let sy = 0; sy < sprite.height; sy++) for (let sx = 0; sx < sprite.width; sx++) {
        const color = sprite.colors[sprite.pixels[sy * sprite.width + sx]];
        if (color !== null && color !== void 0) canvas.rect(x + sx * scale, y + sy * scale, scale, scale, color);
      }
    };
    let metersBottom = 32;
    let meterOffset = 0, splitMeters = false;
    if (ui.countdown !== void 0) {
      const remaining = ui.countdown;
      const seconds = Math.ceil(remaining);
      const clock = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
      const pulse = remaining <= 10 ? 0.5 + 0.5 * Math.cos(remaining * 2 * Math.PI) : 0;
      const desiredScale = remaining > 20 ? 3 : pulse > 0.58 ? 5 : 4;
      const scale = Math.min(desiredScale, Math.max(1, Math.floor((W - 16) / (4 * clock.length - 1))));
      const width = (4 * clock.length - 1) * scale;
      const x = Math.floor((W - width) / 2), bottom = 13 + 5 * scale;
      const color = remaining > 10 ? 16769958 : 16711680 | Math.floor(78 + 79 * pulse) << 8 | Math.floor(94 + 67 * pulse);
      canvas.rect(x - 7, 4, width + 14, bottom - 4, 590872);
      canvas.rect(x - 7, bottom, width + 14, 2, color);
      text(clock, x, 8, color, scale);
      splitMeters = ui.meters.length <= 2 && Math.floor((W - 16) / 3) >= width + 18;
      if (!splitMeters) meterOffset = bottom + 3;
      metersBottom = Math.max(bottom + 2, 32 + meterOffset);
    }
    const slot = Math.floor((W - 16) / (splitMeters ? 3 : Math.max(1, ui.meters.length)));
    ui.meters.forEach((meter, i) => {
      const x = splitMeters && i === 1 ? W - 8 - slot : 8 + i * slot;
      const columns2 = Math.max(1, Math.floor((slot - 4) / 4));
      const iconTop = meterOffset + (meter.label ? 14 : 8);
      if (meter.label) text(meter.label.slice(0, columns2), x, meterOffset + 6, gold);
      if (meter.display === "pips") {
        const full = asset(meter.icon), empty = asset(meter.emptyIcon);
        const count = Math.ceil(meter.max), pipWidth = Math.max(full.width, empty.width);
        const scale = slot >= count * (pipWidth * 2 + 3) ? 2 : 1;
        const perRow = Math.max(1, Math.floor((slot - 1) / (scale * pipWidth + 3)));
        const rowHeight = scale * Math.max(full.height, empty.height) + 3;
        for (let pip = 0; pip < count; pip++) icon(pip < Math.ceil(meter.value) ? meter.icon : meter.emptyIcon, x + pip % perRow * (scale * pipWidth + 3), iconTop + Math.floor(pip / perRow) * rowHeight, scale);
        metersBottom = Math.max(metersBottom, iconTop + Math.ceil(count / perRow) * rowHeight);
      } else {
        if (meter.icon) icon(meter.icon, x, iconTop);
        const left = x + (meter.icon ? asset(meter.icon).width * 2 + 7 : 0);
        if (meter.showValue !== false) {
          const number = `${Math.max(0, Math.ceil(meter.value))}/${Math.ceil(meter.max)}`;
          const scale = number.length * 8 <= slot - (left - x) - 4 ? 2 : 1;
          text(number, left, iconTop + 4, 16773839, scale);
        }
        if (meter.display === "bar") {
          const barWidth = Math.max(0, slot - (left - x) - 4);
          const fill = Math.max(0, Math.min(1, meter.value / meter.max));
          if (meter.showValue === false) {
            const width = Math.min(48, barWidth);
            canvas.rect(left, iconTop + 9, width, 4, ink);
            canvas.rect(left + 1, iconTop + 10, Math.floor(Math.max(0, width - 2) * fill), 2, meter.color);
          } else {
            canvas.rect(left, iconTop + 16, barWidth, 2, ink);
            canvas.rect(left, iconTop + 16, Math.floor(barWidth * fill), 2, meter.color);
          }
        }
      }
    });
    const columns = Math.max(1, Math.floor((W - 16) / 4));
    const top = ui.meters.length ? Math.max(39, metersBottom + 5) : 8;
    if (ui.detail) text(ui.detail.slice(0, columns), 8, top, ui.theme?.muted ?? 12381148);
    if (ui.objective) text(ui.objective.slice(0, columns), 8, top + 10, gold);
    if (ui.heading && (status !== "playing" || paused)) {
      const heading = ui.heading.slice(0, Math.max(1, Math.floor((W - 32) / 8)));
      text(heading, Math.floor((W - heading.length * 8) / 2), top + 26, gold, 2);
    }
    if (ui.panel) {
      const p = ui.panel;
      const { panelColumns, body, bh, bw, bx, y } = floatingPanelLayout(W, H, ui, status, top);
      canvas.rect(bx, y, bw, bh, 590872);
      canvas.rect(bx, y, bw, 2, 16719515);
      canvas.rect(bx, y + bh - 2, bw, 2, 62975);
      canvas.rect(bx, y, 2, bh, 62975);
      canvas.rect(bx + bw - 2, y, 2, bh, 16719515);
      text(p.title.slice(0, panelColumns), bx + 10, y + 7, gold);
      body.forEach((line, i) => text(line, bx + 10, y + 18 + i * 9, 14937833));
      p.choices.forEach((choice, i) => {
        const cy = y + 22 + body.length * 9 + i * 13;
        if (i === p.selected) canvas.rect(bx + 8, cy - 2, bw - 16, 10, 2757716);
        text(`${i === p.selected ? ">" : " "} ${choice}`.slice(0, panelColumns), bx + 10, cy, i === p.selected ? 62975 : 14937833);
      });
      if (p.footer) text(p.footer.slice(0, panelColumns), bx + 10, y + bh - 11, 9105871);
    } else if (ui.grid) {
      renderHudGrid(canvas, ui.grid, W, H, top, text, ui.theme);
    } else if (ui.notice) {
      const lines = wrapText(ui.notice, columns - 5).slice(0, 2);
      const y = top + 25;
      if (ui.noticeIcon) icon(ui.noticeIcon, 8, y - 2, 1);
      const left = ui.noticeIcon ? 8 + asset(ui.noticeIcon).width + 6 : 8;
      lines.forEach((line, i) => text(line, left, y + i * 9, gold));
    }
    if (ui.wheel && ui.wheel.active !== false && ui.wheel.items && ui.wheel.items.length > 0 && !ui.panel && !ui.grid) {
      renderHudWheel(canvas, ui.wheel, W, H, text);
    } else if (ui.slots && ui.slots.length > 0 && !ui.panel && !ui.grid) {
      renderHudSlots(canvas, ui.slots, W, H, text, ui.theme);
    }
    if (ui.prompt) text(ui.prompt.slice(0, columns), 8, H - 12, ui.theme?.muted ?? 14937833);
  }
  function gridLayout(grid, W, H) {
    const cols = Math.max(1, grid.columns);
    const rows2 = Math.max(1, Math.ceil(grid.items.length / cols));
    const sidebar = grid.layout === "sidebar";
    if (sidebar) {
      const padding = grid.padding ?? 10, margin = 10, gap2 = grid.gap ?? 4;
      const panelW2 = Math.min(grid.width ?? 220, W - margin * 2);
      const panelX = W - margin - panelW2, padX2 = panelX + padding;
      const headerH2 = (grid.title ? (grid.textScale ?? 1) * 5 + 12 : 4) + (grid.subtitle ? 13 : 0);
      const footerH2 = grid.footer ? 18 : 4;
      const available = H - margin * 2 - padding * 2 - headerH2 - footerH2 - (rows2 - 1) * gap2;
      const cellH2 = Math.max(1, Math.min(grid.rowHeight ?? 24, Math.floor(available / rows2)));
      const totalH2 = padding * 2 + headerH2 + rows2 * cellH2 + (rows2 - 1) * gap2 + footerH2;
      const y02 = Math.max(margin, Math.floor((H - totalH2) / 2));
      return {
        cols,
        rows: rows2,
        padX: padX2,
        gap: gap2,
        cellW: panelW2 - padding * 2,
        cellH: cellH2,
        headerH: headerH2 + padding,
        footerH: footerH2,
        totalH: totalH2,
        y0: y02,
        panelW: panelW2,
        panelX,
        padding
      };
    }
    const panelW = W - 16;
    const padX = 12, gap = 4;
    const cellW = Math.floor((W - padX * 2 - gap * (cols - 1)) / cols);
    const cellH = rows2 <= 2 ? 22 : 18;
    const headerH = grid.title ? 12 : 4;
    const footerH = grid.footer ? 11 : 4;
    const totalH = headerH + rows2 * cellH + (rows2 - 1) * gap + footerH + 6;
    const y0 = Math.max(44, H - totalH - 16);
    return { cols, rows: rows2, padX, gap, cellW, cellH, headerH, footerH, totalH, y0, panelW, panelX: padX - 4, padding: 4 };
  }
  function roundedRect(canvas, x, y, w, h, radius, color) {
    const r = Math.max(0, Math.min(radius, Math.floor(w / 2), Math.floor(h / 2)));
    canvas.rect(x + r, y, w - r * 2, h, color);
    canvas.rect(x, y + r, w, h - r * 2, color);
    for (let row = 0; row < r; row++) {
      const inset = Math.ceil(r - Math.sqrt(r * r - (r - row - 0.5) ** 2));
      canvas.rect(x + inset, y + row, w - inset * 2, 1, color);
      canvas.rect(x + inset, y + h - row - 1, w - inset * 2, 1, color);
    }
  }
  function buttonLayout(button, W, H) {
    const size = button.size ?? 30, offset = button.offset ?? 0;
    return {
      x: button.anchor === "top-right" ? W - 10 - size - offset : 10 + offset,
      y: button.anchor === "top-right" ? 10 : H - 10 - size,
      w: size,
      h: size
    };
  }
  function hudButtonAt(ui, width, height, x, y) {
    return (ui?.buttons ?? []).some((button) => {
      const box = buttonLayout(button, width, height);
      return x >= box.x && x <= box.x + box.w && y >= box.y && y <= box.y + box.h;
    });
  }
  function calloutLayout(callout, W) {
    return {
      x: 10,
      y: 44,
      w: Math.min(callout.width ?? 240, W - 20),
      h: 42 + callout.lines.length * 12 + (callout.actions.length ? 30 : 0)
    };
  }
  function renderWidgets(canvas, ui) {
    const theme = ui.theme;
    const ink = theme?.text ?? 15858679, accent = theme?.accent ?? 8185036;
    for (const button of ui.buttons ?? []) {
      const { x: x2, y: y2, w: w2, h: h2 } = buttonLayout(button, canvas.width, canvas.height);
      const color = button.disabled ? theme?.muted ?? 10665415 : accent;
      roundedRect(canvas, x2, y2, w2, h2, theme?.radius ?? 6, color);
      roundedRect(canvas, x2 + 1, y2 + 1, w2 - 2, h2 - 2, theme?.radius ?? 6, theme?.surface ?? 1587530);
      const cx = Math.floor(x2 + w2 / 2), cy = Math.floor(y2 + h2 / 2);
      if (button.icon === "menu") {
        for (const dy of [-5, 0, 5]) canvas.rect(cx - 7, cy + dy, 14, 2, color);
      } else if (button.icon === "feed") {
        canvas.rect(cx - 7, cy + 2, 14, 3, color);
        canvas.rect(cx - 5, cy + 5, 10, 3, color);
        for (const [dx, dy] of [[-4, -6], [3, -4], [-1, -1]]) canvas.rect(cx + dx, cy + dy, 2, 2, 16769142);
      } else if (button.icon === "fish") {
        roundedRect(canvas, cx - 8, cy - 4, 13, 9, 4, color);
        canvas.rect(cx + 5, cy - 5, 3, 11, color);
        canvas.rect(cx - 5, cy - 1, 2, 2, theme?.background ?? 860723);
      } else if (button.icon === "flower") {
        canvas.rect(cx - 1, cy, 2, 9, color);
        canvas.rect(cx + 1, cy + 4, 5, 2, color);
        for (const [dx, dy] of [[-5, -4], [2, -4], [-2, -8], [-2, -1]]) {
          roundedRect(canvas, cx + dx, cy + dy, 5, 5, 2, color);
        }
        canvas.rect(cx - 1, cy - 4, 3, 3, 16769142);
      } else if (button.icon === "critter") {
        roundedRect(canvas, cx - 5, cy - 3, 10, 7, 3, color);
        for (const dx of [-7, 5]) {
          canvas.rect(cx + dx, cy - 6, 2, 5, color);
          for (const dy of [0, 4, 7]) canvas.rect(cx + dx, cy + dy, 3, 1, color);
        }
        canvas.rect(cx - 3, cy - 2, 1, 1, ink);
        canvas.rect(cx + 2, cy - 2, 1, 1, ink);
      } else {
        canvas.rect(cx - 7, cy - 3, 4, 6, color);
        canvas.rect(cx - 3, cy - 6, 4, 12, color);
        canvas.rect(cx + 5, cy - 4, 2, 8, color);
        if (button.selected) canvas.rect(cx - 8, cy, 17, 2, ink);
      }
    }
    const callout = ui.callout;
    if (!callout) return;
    const { x, y, w, h } = calloutLayout(callout, canvas.width);
    if (callout.screen) {
      const tx = Math.max(0, Math.min(canvas.width - 1, Math.round(callout.screen.x)));
      const ty = Math.max(0, Math.min(canvas.height - 1, Math.round(callout.screen.y)));
      const sx = x + w, sy = y + h / 2, count = Math.ceil(Math.max(Math.abs(tx - sx), Math.abs(ty - sy)));
      for (let i = 0; i <= count; i++) canvas.rect(
        Math.round(sx + (tx - sx) * i / Math.max(1, count)),
        Math.round(sy + (ty - sy) * i / Math.max(1, count)),
        1,
        1,
        accent
      );
      canvas.rect(tx - 2, ty - 2, 5, 5, accent);
    }
    roundedRect(canvas, x, y, w, h, theme?.radius ?? 6, accent);
    roundedRect(canvas, x + 1, y + 1, w - 2, h - 2, theme?.radius ?? 6, theme?.background ?? 860723);
    canvas.text(callout.title.slice(0, Math.floor((w - 20) / 8)), x + 10, y + 10, ink, 2);
    callout.lines.forEach((line, i) => canvas.text(line.slice(0, Math.floor((w - 20) / 4)), x + 10, y + 29 + i * 12, theme?.muted ?? 10665415));
    const buttonW = Math.floor((w - 20) / Math.max(1, callout.actions.length));
    callout.actions.forEach((a, i) => {
      canvas.rect(
        x + 10 + i * buttonW,
        y + h - 28,
        buttonW - 4,
        20,
        callout.selected === i ? theme?.selected ?? 2512741 : theme?.surface ?? 1587530
      );
      canvas.text(a.label.slice(0, Math.floor((buttonW - 10) / 4)), x + 14 + i * buttonW, y + h - 21, accent);
    });
  }
  function renderHudGrid(canvas, grid, W, H, _top, text, theme) {
    const { cols, padX, gap, cellW, cellH, headerH, totalH, y0, panelW, panelX, padding } = gridLayout(grid, W, H);
    if (grid.layout === "sidebar") {
      const colors = {
        background: 860723,
        surface: 1587530,
        selected: 2512741,
        border: 3560808,
        text: 15858679,
        muted: 10665415,
        accent: 8185036,
        focus: 12845032,
        ...theme
      };
      const radius = theme?.radius ?? 5;
      roundedRect(canvas, panelX - 3, y0 + 4, panelW + 6, totalH, radius + 1, 463390);
      roundedRect(canvas, panelX, y0, panelW, totalH, radius, colors.border);
      roundedRect(canvas, panelX + 1, y0 + 1, panelW - 2, totalH - 2, radius, colors.background);
      const labelScale = Math.min(grid.textScale ?? 1, cellH >= 28 ? 2 : 1);
      const closeW = grid.dismissAction ? 26 : 0;
      if (grid.title) text(
        grid.title.slice(0, Math.max(1, Math.floor((cellW - closeW) / (4 * labelScale)))),
        padX,
        y0 + padding + 2,
        colors.text,
        labelScale
      );
      if (grid.subtitle) text(
        grid.subtitle.slice(0, Math.floor(cellW / 4)),
        padX,
        y0 + padding + labelScale * 5 + 9,
        colors.accent
      );
      if (grid.dismissAction) {
        roundedRect(canvas, panelX + panelW - padding - 22, y0 + padding - 2, 22, 22, 4, colors.surface);
        text("X", panelX + panelW - padding - 14, y0 + padding + 5, colors.muted, 2);
      }
      grid.items.forEach((item, i) => {
        const x = padX, y = y0 + headerH + i * (cellH + gap);
        const focus = item.selected === true;
        roundedRect(canvas, x, y, cellW, cellH, radius, focus ? colors.focus : colors.surface);
        if (focus) roundedRect(canvas, x + 2, y + 2, cellW - 4, cellH - 4, Math.max(0, radius - 1), colors.selected);
        const accent = item.disabled ? colors.muted : item.color ?? colors.accent;
        canvas.rect(x + 7, y + 7, 2, Math.max(1, cellH - 14), accent);
        const left = x + 17, maxChars2 = Math.max(1, Math.floor((cellW - 27) / (4 * labelScale)));
        text(item.label.slice(0, maxChars2), left, y + 6, item.disabled ? colors.muted : colors.text, labelScale);
        const sub = item.sub || item.badge;
        if (sub && cellH >= 22) text(
          sub.slice(0, Math.floor((cellW - 27) / 4)),
          left,
          y + 6 + labelScale * 5 + 5,
          item.disabled ? colors.muted : colors.accent
        );
      });
      if (grid.footer) text(grid.footer.slice(0, Math.floor(cellW / 4)), padX, y0 + totalH - padding - 7, colors.muted);
      return;
    }
    canvas.rect(padX - 4, y0, panelW, totalH, 590872);
    canvas.rect(padX - 4, y0, panelW, 1, 62975);
    canvas.rect(padX - 4, y0 + totalH - 1, panelW, 1, 16719515);
    if (grid.title) {
      text(grid.title.slice(0, Math.floor((panelW - 8) / 4)), padX, y0 + 4, 62975);
    }
    const maxChars = Math.max(1, Math.floor((cellW - 6) / 4));
    grid.items.forEach((item, i) => {
      const col = i % cols, row = Math.floor(i / cols);
      const x = padX + col * (cellW + gap);
      const y = y0 + headerH + row * (cellH + gap);
      const accent = item.color ?? 62975;
      const bg = item.selected ? 2495053 : item.disabled ? 919580 : 1247785;
      const border = item.selected ? 16770560 : item.disabled ? 3877992 : accent;
      canvas.rect(x, y, cellW, cellH, bg);
      canvas.rect(x, y, cellW, 1, border);
      canvas.rect(x, y + cellH - 1, cellW, 1, border);
      canvas.rect(x, y, 1, cellH, border);
      canvas.rect(x + cellW - 1, y, 1, cellH, border);
      if (item.selected) canvas.rect(x + 1, y + 1, cellW - 2, 1, accent);
      const textColor = item.selected ? 16770560 : item.disabled ? 6705817 : 16054271;
      text(item.label.slice(0, maxChars), x + 3, y + 4, textColor);
      if (item.sub) {
        text(item.sub.slice(0, maxChars), x + 3, y + 12, item.selected ? 62975 : accent);
      } else if (item.badge) {
        text(item.badge.slice(0, maxChars), x + 3, y + 12, item.selected ? 62975 : accent);
      }
    });
    if (grid.footer) {
      text(grid.footer.slice(0, Math.floor((panelW - 8) / 4)), padX, y0 + totalH - 9, 16770560);
    }
  }
  function slotsLayout(slots, W, H) {
    const gap = 3, margin = 8;
    const totalW = W - margin * 2;
    const slotW = Math.floor((totalW - gap * (slots.length - 1)) / slots.length);
    const slotH = 12;
    const y = H - 27;
    return { gap, margin, slotW, slotH, y };
  }
  function renderHudSlots(canvas, slots, W, H, text, theme) {
    const { gap, margin, slotW, slotH, y } = slotsLayout(slots, W, H);
    const maxChars = Math.max(1, Math.floor((slotW - 4) / 4));
    slots.forEach((slot, i) => {
      const x = margin + i * (slotW + gap);
      const bg = slot.selected ? theme?.selected ?? 2495053 : slot.locked ? theme?.background ?? 590872 : theme?.surface ?? 1247785;
      const border = slot.selected ? theme?.focus ?? 16770560 : slot.locked ? theme?.border ?? 2891853 : theme?.border ?? slot.color;
      canvas.rect(x, y, slotW, slotH, bg);
      canvas.rect(x, y, slotW, 1, border);
      canvas.rect(x, y + slotH - 1, slotW, 1, border);
      canvas.rect(x, y, 1, slotH, border);
      canvas.rect(x + slotW - 1, y, 1, slotH, border);
      const labelColor = slot.selected ? theme?.focus ?? 16770560 : slot.locked ? theme?.muted ?? 5390970 : theme?.text ?? slot.color;
      const label = slot.label.slice(0, maxChars);
      const tx = x + Math.max(2, Math.floor((slotW - label.length * 4) / 2));
      text(label, tx, y + 4, labelColor);
    });
  }
  function wheelLayout(wheel, W, H) {
    const items = wheel.items || [];
    const cx = Math.floor(W / 2);
    const cy = Math.floor(H / 2) - 6;
    const radius = Math.min(88, Math.floor(H * 0.28));
    const itemW = 56;
    const itemH = 18;
    const hubW = 108;
    const hubH = 34;
    return { items, cx, cy, radius, itemW, itemH, hubW, hubH };
  }
  function renderHudWheel(canvas, wheel, W, H, text) {
    const { items, cx, cy, radius, itemW, itemH, hubW, hubH } = wheelLayout(wheel, W, H);
    if (!items.length) return;
    const bgPad = radius + 38;
    canvas.rect(cx - bgPad, cy - radius - 20, bgPad * 2, (radius + 20) * 2, 394002);
    canvas.rect(cx - bgPad, cy - radius - 20, bgPad * 2, 1, 1773883);
    canvas.rect(cx - bgPad, cy + radius + 20 - 1, bgPad * 2, 1, 1773883);
    canvas.rect(cx - bgPad, cy - radius - 20, 1, (radius + 20) * 2, 1773883);
    canvas.rect(cx + bgPad - 1, cy - radius - 20, 1, (radius + 20) * 2, 1773883);
    const selectedItem = items.find((it) => it.selected) || items[0];
    items.forEach((item, i) => {
      const angle = -Math.PI / 2 + i * 2 * Math.PI / items.length;
      const nx = Math.round(cx + Math.cos(angle) * radius);
      const ny = Math.round(cy + Math.sin(angle) * radius);
      const spokeColor = item.selected ? 62975 : item.locked ? 1642291 : 3617891;
      const steps = 8;
      for (let s = 2; s < steps; s++) {
        const t = s / steps;
        const sx = Math.round(cx + (nx - cx) * t);
        const sy = Math.round(cy + (ny - cy) * t);
        canvas.rect(sx, sy, 1, 1, spokeColor);
      }
    });
    const hubBorder = selectedItem ? selectedItem.selected ? 16770560 : selectedItem.color : 62975;
    canvas.rect(cx - hubW / 2, cy - hubH / 2, hubW, hubH, 1313579);
    canvas.rect(cx - hubW / 2, cy - hubH / 2, hubW, 1, hubBorder);
    canvas.rect(cx - hubW / 2, cy + hubH / 2 - 1, hubW, 1, hubBorder);
    canvas.rect(cx - hubW / 2, cy - hubH / 2, 1, hubH, hubBorder);
    canvas.rect(cx + hubW / 2 - 1, cy - hubH / 2, 1, hubH, hubBorder);
    if (selectedItem?.selected) {
      canvas.rect(cx - hubW / 2 + 1, cy - hubH / 2 + 1, hubW - 2, 1, 62975);
    }
    const titleText = (wheel.title || "WEAPON WHEEL").slice(0, 20);
    const titleX = cx - Math.floor(titleText.length * 4 / 2);
    text(titleText, titleX, cy - hubH / 2 + 3, 62975);
    const selName = (selectedItem ? selectedItem.label : "").slice(0, 20);
    const selX = cx - Math.floor(selName.length * 4 / 2);
    text(selName, selX, cy - 2, 16770560);
    const subPrompt = "[TAB/Q/E] SELECT".slice(0, 20);
    const subX = cx - Math.floor(subPrompt.length * 4 / 2);
    text(subPrompt, subX, cy + hubH / 2 - 9, 9105871);
    const maxChars = Math.max(1, Math.floor((itemW - 4) / 4));
    items.forEach((item, i) => {
      const angle = -Math.PI / 2 + i * 2 * Math.PI / items.length;
      const nx = Math.round(cx + Math.cos(angle) * radius);
      const ny = Math.round(cy + Math.sin(angle) * radius);
      const x = nx - Math.floor(itemW / 2);
      const y = ny - Math.floor(itemH / 2);
      const bg = item.selected ? 3020889 : item.locked ? 656663 : 1313579;
      const border = item.selected ? 16770560 : item.locked ? 2891853 : item.color;
      canvas.rect(x, y, itemW, itemH, bg);
      canvas.rect(x, y, itemW, 1, border);
      canvas.rect(x, y + itemH - 1, itemW, 1, border);
      canvas.rect(x, y, 1, itemH, border);
      canvas.rect(x + itemW - 1, y, 1, itemH, border);
      if (item.selected) {
        canvas.rect(x + 1, y + 1, itemW - 2, 1, 62975);
        canvas.rect(x - 2, y - 2, itemW + 4, 1, 16770560);
        canvas.rect(x - 2, y + itemH + 1, itemW + 4, 1, 16770560);
      }
      const labelColor = item.selected ? 16770560 : item.locked ? 5588087 : item.color;
      const label = item.label.slice(0, maxChars);
      const tx = x + Math.max(2, Math.floor((itemW - label.length * 4) / 2));
      text(label, tx, y + 3, labelColor);
      const sub = item.locked ? "LOCKED" : item.sub || (item.selected ? "EQUIPPED" : "READY");
      const subColor = item.selected ? 62975 : item.locked ? 4010073 : 9105871;
      const sx = x + Math.max(2, Math.floor((itemW - sub.slice(0, maxChars).length * 4) / 2));
      text(sub.slice(0, maxChars), sx, y + 10, subColor);
    });
  }
  function collectHudHitRegions(width, height, ui, status, paused) {
    if (!ui) return [];
    const regions = [];
    for (const button of ui.buttons ?? []) {
      if (!button.disabled) regions.push({ ...buttonLayout(button, width, height), action: button.action, args: [] });
    }
    if (ui.callout) {
      const c = ui.callout, { x, y, w, h } = calloutLayout(c, width);
      const bw = Math.floor((w - 20) / Math.max(1, c.actions.length));
      c.actions.forEach((a, i) => regions.push({ x: x + 10 + i * bw, y: y + h - 28, w: bw - 4, h: 20, action: a.action, args: [] }));
      if (c.dismissAction) {
        for (const [rx, ry, rw, rh] of [
          [0, 0, x, height],
          [x + w, 0, width - x - w, height],
          [x, 0, w, y],
          [x, y + h, w, height - y - h]
        ]) {
          if (rw > 0 && rh > 0) regions.push({ x: rx, y: ry, w: rw, h: rh, action: c.dismissAction, args: [] });
        }
      }
      return regions;
    }
    if (ui.panel && ui.panel.choiceActions?.length) {
      const p = ui.panel;
      const top = ui.meters.length ? 44 : 8;
      const { body, bw, bx, y } = floatingPanelLayout(width, height, ui, status, top);
      p.choices.forEach((_, i) => {
        const ca = p.choiceActions?.[i];
        if (!ca) return;
        const cy = y + 22 + body.length * 9 + i * 13;
        regions.push({ x: bx + 8, y: cy - 3, w: bw - 16, h: 12, action: ca.action, args: ca.args ?? [] });
      });
    } else if (ui.grid) {
      const { cols, padX, gap, cellW, cellH, headerH, y0, panelW, panelX, totalH, padding } = gridLayout(ui.grid, width, height);
      ui.grid.items.forEach((item, i) => {
        if (!item.action || item.disabled) return;
        const col = i % cols, row = Math.floor(i / cols);
        regions.push({
          x: padX + col * (cellW + gap),
          y: y0 + headerH + row * (cellH + gap),
          w: cellW,
          h: cellH,
          action: item.action,
          args: item.args ?? []
        });
      });
      if (ui.grid.layout === "sidebar") {
        const action = ui.grid.dismissAction;
        if (action) {
          regions.push({ x: panelX + panelW - padding - 22, y: y0 + padding - 2, w: 22, h: 22, action, args: [] });
          for (const [x, y, w, h] of [
            [0, 0, panelX, height],
            [panelX + panelW, 0, width - panelX - panelW, height],
            [panelX, 0, panelW, y0],
            [panelX, y0 + totalH, panelW, height - y0 - totalH]
          ]) if (w > 0 && h > 0) regions.push({ x, y, w, h, action, args: [] });
        }
        return regions;
      }
    }
    if (ui.wheel && ui.wheel.active !== false && ui.wheel.items && ui.wheel.items.length > 0 && status === "playing" && !paused) {
      const { items, cx, cy, radius, itemW, itemH } = wheelLayout(ui.wheel, width, height);
      items.forEach((item, i) => {
        if (!item.action || item.locked) return;
        const angle = -Math.PI / 2 + i * 2 * Math.PI / items.length;
        const nx = Math.round(cx + Math.cos(angle) * radius);
        const ny = Math.round(cy + Math.sin(angle) * radius);
        regions.push({
          x: nx - Math.floor(itemW / 2),
          y: ny - Math.floor(itemH / 2),
          w: itemW,
          h: itemH,
          action: item.action,
          args: item.args ?? []
        });
      });
    } else if (ui.slots && ui.slots.length > 0 && status === "playing" && !paused) {
      const { gap, margin, slotW, slotH, y } = slotsLayout(ui.slots, width, height);
      ui.slots.forEach((slot, i) => {
        if (!slot.action || slot.locked) return;
        regions.push({
          x: margin + i * (slotW + gap),
          y,
          w: slotW,
          h: slotH,
          action: slot.action,
          args: slot.args ?? []
        });
      });
    }
    return regions;
  }
  function renderHud(canvas, ui, status, paused, sprites = {}) {
    if (ui.cinema) {
      const c = ui.cinema, W2 = canvas.width, H2 = canvas.height, scale = c.scale ?? 2;
      canvas.rect(0, 0, W2, Math.floor(H2 * 0.1), 198419);
      canvas.rect(0, Math.floor(H2 * 0.96), W2, H2, 198419);
      const centered = (line, y, color, size = 1, clip2) => canvas.text(line, Math.floor((W2 - (line.length * 4 - 1) * size) / 2), y, color, size, clip2);
      if (ui.heading) centered(ui.heading, 10, 10283741);
      const clip = { top: Math.floor(H2 * (c.top ?? 0.55)), bottom: Math.floor(H2 * (c.bottom ?? 0.94)) };
      c.lines.forEach((line, i) => {
        const y = Math.floor(clip.bottom - c.offset + i * (c.spacing ?? 18));
        if (y + 5 * scale > clip.top && y < clip.bottom) centered(line, y, 15003369, scale, clip);
      });
      if (ui.prompt) centered(ui.prompt, H2 - 8, 9284536);
      return;
    }
    if (ui.reticle && status === "playing" && !paused) {
      const x = Math.floor(canvas.width / 2), y = Math.floor(canvas.height / 2);
      canvas.rect(x - 7, y - 1, 5, 3, 593948);
      canvas.rect(x + 3, y - 1, 5, 3, 593948);
      canvas.rect(x - 1, y - 7, 3, 5, 593948);
      canvas.rect(x - 1, y + 3, 3, 5, 593948);
      canvas.rect(x - 6, y, 3, 1, 12187135);
      canvas.rect(x + 4, y, 3, 1, 12187135);
      canvas.rect(x, y - 6, 1, 3, 12187135);
      canvas.rect(x, y + 4, 1, 3, 12187135);
    }
    if (ui.damageDirection && status === "playing" && !paused) {
      const x = ui.damageDirection < 0 ? 4 : canvas.width - 8, y = Math.floor(canvas.height * 0.55);
      canvas.rect(x, y - 13, 4, 26, 15756162);
      canvas.rect(x + (ui.damageDirection < 0 ? 4 : -4), y - 7, 4, 14, 16761223);
    }
    if (ui.map) renderMap(canvas, ui.map);
    if (ui.style === "floating") {
      renderFloatingHud(canvas, ui, status, paused, sprites);
      renderWidgets(canvas, ui);
      return;
    }
    if (ui.textScale === 2) {
      renderLargeHud(canvas, ui, status, paused);
      return;
    }
    const W = canvas.width, H = canvas.height;
    const columns = Math.max(1, Math.floor((W - 12) / 4));
    const panelColumns = Math.max(1, Math.floor((W - 48) / 4));
    const width = Math.floor((W - 16) / Math.max(1, ui.meters.length));
    const topHeight = ui.detail ? 25 : ui.meters.length ? 18 : 0;
    if (topHeight) canvas.rect(0, 0, W, topHeight, 725275);
    ui.meters.forEach((m, i) => {
      const x = 6 + i * width;
      canvas.text(`${m.label} ${Math.ceil(m.value)}/${Math.ceil(m.max)}`, x, 3, m.color);
      canvas.rect(x, 11, width - 6, 5, 2569285);
      canvas.rect(x, 11, Math.floor((width - 6) * Math.max(0, Math.min(1, m.value / m.max))), 5, m.color);
    });
    canvas.text(ui.detail.slice(0, columns), 6, 19, 11913694);
    if (ui.objective) {
      canvas.rect(0, topHeight, W, 11, 1515827);
      canvas.text(ui.objective.slice(0, columns), 6, topHeight + 3, 15914378);
    }
    const heading = (status !== "playing" || paused) && ui.heading ? ui.heading.slice(0, Math.max(1, Math.floor((W - 32) / 12))) : "";
    if (heading) {
      canvas.rect(16, 40, W - 32, 26, 725275);
      canvas.text(heading, Math.floor((W - heading.length * 12) / 2), 44, 15914378, 3);
    }
    function renderLargeHud(canvas2, ui2, status2, paused2) {
      const W2 = canvas2.width, H2 = canvas2.height;
      const columns2 = Math.max(1, Math.floor((W2 - 12) / 8));
      const text = (value, x, y, color = 16777215) => canvas2.text(value, x, y, color, 2);
      let top = 0;
      if (ui2.meters.length) {
        const width2 = Math.floor((W2 - 12) / ui2.meters.length);
        canvas2.rect(0, 0, W2, 23, 725275);
        ui2.meters.forEach((meter, i) => {
          const x = 6 + i * width2;
          const label = `${meter.label} ${Math.ceil(meter.value)}/${Math.ceil(meter.max)}`;
          const available = Math.max(1, Math.floor((width2 - 6) / 8));
          const short = `${meter.label.slice(0, 1)} ${Math.ceil(meter.value)}/${Math.ceil(meter.max)}`;
          text((label.length <= available ? label : short).slice(0, available), x, 3, meter.color);
          canvas2.rect(x, 16, width2 - 6, 4, 2569285);
          canvas2.rect(x, 16, Math.floor((width2 - 6) * Math.max(0, Math.min(1, meter.value / meter.max))), 4, meter.color);
        });
        top = 23;
      }
      const strip = (value, color) => {
        if (!value) return;
        const lines = wrapText(value, columns2).slice(0, 2);
        canvas2.rect(0, top, W2, lines.length * 12 + 6, 1515827);
        lines.forEach((line, i) => text(line, 6, top + 3 + i * 12, color));
        top += lines.length * 12 + 6;
      };
      strip(ui2.objective, 15914378);
      if (ui2.heading && (status2 !== "playing" || paused2)) strip(ui2.heading, 15914378);
      if (ui2.meters.length < 3 && !ui2.panel) strip(ui2.detail, 11913694);
      const prompt2 = paused2 && !ui2.heading ? "PAUSED - P TO RESUME" : ui2.prompt;
      const promptLines = wrapText(prompt2, columns2).slice(0, 2);
      const bottom = H2 - promptLines.length * 12 - 6;
      if (ui2.panel) {
        const panel = ui2.panel;
        const rows2 = Math.max(0, Math.floor((bottom - top - 8) / 12));
        const title = wrapText(panel.title, columns2).slice(0, 1);
        const footer = wrapText(panel.footer, columns2).slice(0, 1);
        const choices = panel.choices.map((choice, i) => `${i === panel.selected ? ">" : " "} ${i + 1} ${choice}`.slice(0, columns2));
        const bodyRows = Math.max(0, rows2 - title.length - footer.length - choices.length);
        const lines = [...title, ...wrapText(panel.body, columns2).slice(0, bodyRows), ...choices, ...footer].slice(0, rows2);
        canvas2.rect(0, top, W2, lines.length * 12 + 8, 725275);
        lines.forEach((line, i) => text(line, 6, top + 4 + i * 12, i === 0 ? 15914378 : 11913694));
      } else {
        const noticeRows = Math.max(0, Math.min(2, Math.floor((bottom - top - 40) / 12)));
        const lines = wrapText(ui2.notice, columns2).slice(0, noticeRows);
        if (lines.length) {
          canvas2.rect(0, top, W2, lines.length * 12 + 6, 1515827);
          lines.forEach((line, i) => text(line, 6, top + 3 + i * 12, 15914378));
        }
        if (status2 === "playing" && !paused2) {
          const x = W2 >> 1, y = H2 >> 1;
          canvas2.rect(x - 3, y, 7, 1, 16777215);
          canvas2.rect(x, y - 3, 1, 7, 16777215);
        }
      }
      canvas2.rect(0, bottom, W2, H2 - bottom, 725275);
      promptLines.forEach((line, i) => text(line, 6, bottom + 3 + i * 12));
    }
    if (ui.notice && !ui.panel) {
      const noticeY = heading ? 70 : 40;
      const lines = wrapText(ui.notice, Math.max(1, Math.floor((W - 32) / 4))).slice(0, 2);
      canvas.rect(12, noticeY, W - 24, lines.length * 8 + 8, 1515827);
      lines.forEach((line, i) => canvas.text(line, 16, noticeY + 4 + i * 8, 15914378));
    }
    if (ui.panel) {
      const p = ui.panel;
      const camp = status !== "playing" || paused;
      const body = wrapText(p.body, panelColumns).slice(0, camp ? 3 : 2);
      const bh = 35 + body.length * 8 + p.choices.length * 12;
      const by = camp ? heading ? 70 : 44 : H - bh - 18;
      canvas.rect(16, by, W - 32, bh, 725275);
      canvas.rect(16, by, W - 32, 2, 15914378);
      canvas.text(p.title.slice(0, panelColumns), 24, by + 7, 15914378);
      body.forEach((line, i) => canvas.text(line, 24, by + 18 + i * 8, 11913694));
      p.choices.forEach((choice, i) => {
        const y = by + 22 + body.length * 8 + i * 12;
        if (i === p.selected) canvas.rect(22, y - 2, W - 44, 10, 3163228);
        canvas.text(`${i === p.selected ? ">" : " "} ${i + 1} ${choice}`.slice(0, panelColumns), 24, y, i === p.selected ? 16777215 : 11913694);
      });
      canvas.text(p.footer.slice(0, panelColumns), 24, by + bh - 8, 8312492);
    } else if (!ui.map) {
      const x = W >> 1, y = H >> 1;
      canvas.rect(x - 3, y, 2, 1, 16777215);
      canvas.rect(x + 2, y, 2, 1, 16777215);
      canvas.rect(x, y - 3, 1, 2, 16777215);
      canvas.rect(x, y + 2, 1, 2, 16777215);
    }
    const prompt = paused && !ui.heading ? "PAUSED - P OR PAUSE BUTTON TO RESUME" : ui.prompt;
    if (prompt) {
      canvas.rect(0, H - 14, W, 14, 725275);
      canvas.text(prompt.slice(0, columns), 6, H - 9, 16777215);
    }
  }
  function renderMap(canvas, map) {
    const width = map.expanded ? canvas.width - 48 : 124, height = map.expanded ? canvas.height - 126 : 67;
    const x = map.expanded ? 24 : canvas.width - width - 8, y = map.expanded ? 91 : 90;
    canvas.rect(x - 3, y - 10, width + 6, height + 15, 726822);
    canvas.text("EXPLORATION MAP", x, y - 7, 10809296);
    const point = (n) => ({ x: x + 8 + n.x * (width - 24) / 100, y: y + 8 + n.y * (height - 24) / 100 });
    for (const link of map.links) {
      const from = map.nodes.find((n) => n.id === link.from), to = map.nodes.find((n) => n.id === link.to);
      if (!from.visited && !to.visited) continue;
      const a = point(from), b = point(to), color = link.shortcut ? 5828565 : from.locked || to.locked ? 9327208 : 4549237;
      if (link.shortcut) {
        for (let px = Math.min(a.x, b.x); px <= Math.max(a.x, b.x); px += 5) canvas.rect(px, a.y, 2, 1, color);
        for (let py = Math.min(a.y, b.y); py <= Math.max(a.y, b.y); py += 5) canvas.rect(b.x, py, 1, 2, color);
      } else {
        canvas.rect(Math.min(a.x, b.x), a.y, Math.abs(b.x - a.x) + 1, 1, color);
        canvas.rect(b.x, Math.min(a.y, b.y), 1, Math.abs(b.y - a.y) + 1, color);
      }
    }
    for (const node of map.nodes) {
      const p = point(node), current = node.id === map.current;
      const color = current ? 5828565 : node.locked ? 15756162 : node.visited ? 7196300 : 5465474;
      canvas.rect(p.x - 3, p.y - 2, 7, 5, color);
      if (current) canvas.rect(p.x - 1, p.y - 1, 3, 3, 16777215);
      if (map.expanded) canvas.text(node.visited || node.locked ? node.label : "???", p.x - 8, p.y + 5, color);
    }
  }

  // src/pixel3d/tether.ts
  function validateTether(value) {
    const validPoint = (p) => Array.isArray(p) && p.length === 3 && p.every((n) => Number.isFinite(n) && Math.abs(n) <= 1e6);
    const tether = value;
    if (!tether || !Array.isArray(tether.points) || tether.points.length < 2 || tether.points.length > 32 || !tether.points.every(validPoint)) {
      throw new Error("Pixel-3d tether needs 2 to 32 finite [x,y,z] points within one million tiles");
    }
    if (!Number.isFinite(tether.radius) || tether.radius < 2e-3 || tether.radius > 2 || !Number.isInteger(tether.color) || tether.color < 0 || tether.color > 16777215 || tether.visible !== void 0 && typeof tether.visible !== "boolean") {
      throw new Error("Pixel-3d tether needs a radius from .002 to 2, an RGB color, and an optional boolean visible");
    }
    const slack = tether.slack ?? 0;
    if (!Number.isFinite(slack) || slack < 0 || slack > 32 || slack > 0 && tether.points.length !== 2) {
      throw new Error("Pixel-3d tether slack must be 0 to 32 and needs exactly two points when nonzero");
    }
    return tether;
  }
  function tetherModel(joint, color = 4294967295) {
    return { blocks: [{ from: [-0.5, -0.5, -0.5], size: [1, 1, 1], shape: joint ? "sphere" : "cylinder", color }] };
  }
  function* tetherPieces(tether) {
    if (tether.visible === false) return;
    let points = tether.points;
    if (tether.slack) {
      const [a, b] = points;
      const slack = tether.slack;
      points = Array.from({ length: 9 }, (_, i) => {
        const t = i / 8;
        return [
          a[0] + (b[0] - a[0]) * t,
          a[1] + (b[1] - a[1]) * t,
          a[2] + (b[2] - a[2]) * t - 4 * slack * t * (1 - t)
        ];
      });
    }
    const scale = tether.radius * 2;
    let lastJoint;
    for (let i = 1; i < points.length; i++) {
      const a = points[i - 1], b = points[i];
      const dx = b[0] - a[0], dy = b[1] - a[1], dz = b[2] - a[2];
      const length = Math.hypot(dx, dy, dz);
      if (length < 1e-6) continue;
      if (!lastJoint) yield { x: a[0], y: a[1], z: a[2], scale, joint: true };
      yield {
        x: (a[0] + b[0]) / 2,
        y: (a[1] + b[1]) / 2,
        z: (a[2] + b[2]) / 2,
        angle: Math.atan2(dy, dx) * 180 / Math.PI,
        scale,
        joint: false,
        axisTilt: Math.atan2(Math.hypot(dx, dy), dz),
        axialScale: length / scale
      };
      yield { x: b[0], y: b[1], z: b[2], scale, joint: true };
      lastJoint = b;
    }
  }

  // src/pixel3d/lighting.ts
  function validatePointLights(value) {
    if (!Array.isArray(value) || value.length > 8) throw new Error("Pixel-3d lights needs an array of up to 8 point lights");
    return value.map((light) => {
      if (!light || typeof light !== "object") throw new Error("Pixel-3d point light must be an object");
      const { x, y, z, radius, intensity, color } = light;
      const rgb2 = typeof color === "string" && /^#[0-9a-f]{6}$/i.test(color) ? parseInt(color.slice(1), 16) : color;
      if (![x, y, z, radius, intensity].every(Number.isFinite) || radius <= 0 || radius > 64 || intensity < 0 || intensity > 1 || !Number.isInteger(rgb2) || rgb2 < 0 || rgb2 > 16777215) {
        throw new Error("Pixel-3d point light needs finite x/y/z, radius in (0, 64], intensity in [0, 1], and an RGB color");
      }
      return { x, y, z, radius, intensity, color: rgb2 };
    });
  }
  function lightFrame(lights, buffer, depth, width, height, camera, dirX, dirY, fovScale, rowOrigin = height / 2) {
    const eye = camera.height ?? 0.5;
    const pitch = (camera.pitch ?? 0) * Math.PI / 180;
    const cp = Math.cos(pitch), sp = Math.sin(pitch);
    const columnStep = 2 * fovScale / width;
    for (const light of lights) {
      if (light.intensity <= 0) continue;
      const dx = light.x - camera.x, dy = light.y - camera.y, dz = light.z - eye;
      const heading = dx * dirX + dy * dirY;
      const forward = heading * cp + dz * sp;
      const up = dz * cp - heading * sp;
      const side = -dx * dirY + dy * dirX;
      const radius = light.radius, near = forward - radius, far = forward + radius;
      if (far <= 0) continue;
      let left = 0, right = width, top = 0, bottom = height;
      if (near > 0) {
        const xMin = (side - radius) / (side - radius < 0 ? near : far);
        const xMax = (side + radius) / (side + radius > 0 ? near : far);
        const yMin = (up - radius) / (up - radius < 0 ? near : far);
        const yMax = (up + radius) / (up + radius > 0 ? near : far);
        left = Math.max(0, Math.floor((xMin / fovScale + 1) * width / 2));
        right = Math.min(width, Math.ceil((xMax / fovScale + 1) * width / 2) + 1);
        top = Math.max(0, Math.floor(rowOrigin - yMax * height - 0.5));
        bottom = Math.min(height, Math.ceil(rowOrigin - yMin * height - 0.5) + 1);
      }
      const radiusSquared = radius * radius;
      const red = (light.color >>> 16) * light.intensity;
      const green = (light.color >>> 8 & 255) * light.intensity;
      const blue = (light.color & 255) * light.intensity;
      for (let y = top; y < bottom; y++) {
        const rayUp = (rowOrigin - y - 0.5) / height;
        for (let x = left; x < right; x++) {
          const i = y * width + x, distance = depth[i];
          if (!Number.isFinite(distance) || distance < near || distance > far) continue;
          const atSide = distance * (x * columnStep - fovScale) - side;
          const atUp = distance * rayUp - up;
          const atForward = distance - forward;
          const distanceSquared = atSide * atSide + atUp * atUp + atForward * atForward;
          if (distanceSquared >= radiusSquared) continue;
          const edge = 1 - distanceSquared / radiusSquared, amount = edge * edge;
          const color = buffer[i];
          const r = Math.min(255, (color & 255) + red * amount) | 0;
          const g = Math.min(255, (color >>> 8 & 255) + green * amount) | 0;
          const b = Math.min(255, (color >>> 16 & 255) + blue * amount) | 0;
          buffer[i] = (4278190080 | b << 16 | g << 8 | r) >>> 0;
        }
      }
    }
  }

  // src/pixel3d/raycaster.ts
  var packed = (rgb2) => (4278190080 | (rgb2 & 255) << 16 | rgb2 & 65280 | rgb2 >>> 16 & 255) >>> 0;
  var FONT = {
    A: "010101111101101",
    B: "110101110101110",
    C: "011100100100011",
    D: "110101101101110",
    E: "111100110100111",
    F: "111100110100100",
    G: "011100101101011",
    H: "101101111101101",
    I: "111010010010111",
    J: "001001001101010",
    K: "101101110101101",
    L: "100100100100111",
    M: "101111111101101",
    N: "101111111111101",
    O: "010101101101010",
    P: "110101110100100",
    Q: "010101101111011",
    R: "110101110101101",
    S: "011100010001110",
    T: "111010010010010",
    U: "101101101101111",
    V: "101101101101010",
    W: "101101111111101",
    X: "101101010101101",
    Y: "101101010010010",
    Z: "111001010100111",
    "0": "111101101101111",
    "1": "010110010010111",
    "2": "110001010100111",
    "3": "110001010001110",
    "4": "101101111001001",
    "5": "111100110001110",
    "6": "011100111101111",
    "7": "111001010010010",
    "8": "111101111101111",
    "9": "111101111001110",
    ":": "000010000010000",
    "-": "000000111000000",
    "!": "010010010000010",
    "%": "101001010100101",
    "[": "011010010010011",
    "]": "110010010010110",
    "(": "010100100100010",
    ")": "010001001001010",
    "/": "001010010010100",
    ".": "000000000000010",
    ",": "000000000010010",
    "?": "110001010000010",
    "|": "010010010010010",
    "+": "000010111010000",
    "_": "000000000000111",
    ">": "100010001010100",
    "<": "001010100010001",
    " ": "000000000000000"
  };
  var Raycaster3D = class {
    constructor(config) {
      this.config = config;
      this.hudScale = 1;
      this.drawScale = 1;
      this.silhouettes = false;
      this.outlineColor = 4278190080;
      this.deferredColor = new Uint32Array(0);
      this.deferredOverlay = new Uint32Array(0);
      this.width = config.width;
      this.height = config.height;
      this.fov = config.fov || 66;
      this.silhouettes = Boolean(config.outline);
      if (config.outlineColor !== void 0) this.outlineColor = packed(config.outlineColor);
      this.buffer = new Uint32Array(this.width * this.height);
      this.zBuffer = new Float64Array(this.width);
      this.pixelDepth = new Float64Array(this.width * this.height);
      this.setMap(config.map);
    }
    get enhancedLighting() {
      return this.enhanced !== void 0;
    }
    setEnhancedLighting(enabled) {
      if (enabled) this.enhanced ?? (this.enhanced = new EnhancedLighting());
      else this.enhanced = void 0;
    }
    get outlineRadius() {
      return this.silhouettes ? Math.max(1, Math.round(this.hudScale)) : 0;
    }
    setMap(map) {
      const height = map.ceilingHeight ?? 1;
      if (!Number.isFinite(height) || height <= 0.5 || height > 16) {
        throw new Error("Map ceilingHeight must be greater than 0.5 and at most 16 tiles");
      }
      this.config.map = map;
    }
    resize(width, height, hudScale = 1) {
      if (!Number.isInteger(width) || !Number.isInteger(height) || width < 1 || height < 1 || width > 2048 || height > 2048 || width * height > 1048576) throw new Error("Invalid pixel3d viewport size");
      if (!Number.isFinite(hudScale) || hudScale <= 0) throw new Error("Invalid pixel3d HUD scale");
      const scaleChanged = this.hudScale !== hudScale;
      this.hudScale = hudScale;
      if (width === this.width && height === this.height) return scaleChanged;
      this.width = this.config.width = width;
      this.height = this.config.height = height;
      this.buffer = new Uint32Array(width * height);
      this.zBuffer = new Float64Array(width);
      this.pixelDepth = new Float64Array(width * height);
      return true;
    }
    setPalette(colors, silhouettes = false) {
      if (colors === void 0) {
        this.palette = void 0;
        this.silhouettes = silhouettes || Boolean(this.config.outline);
        return;
      }
      if (colors.length < 2 || colors.length > 16 || !colors.every((color) => Number.isInteger(color) && color >= 0 && color <= 16777215)) {
        throw new Error("Pixel-3d palette needs 2 to 16 RGB colors, from darkest to lightest");
      }
      this.palette = Uint32Array.from({ length: 256 }, (_, light) => packed(colors[Math.floor(light * colors.length / 256)]));
      this.silhouettes = silhouettes || Boolean(this.config.outline);
    }
    /** Pick visible model pixels, with a small near-miss allowance for touch. */
    projectPoint(camera, point) {
      const dx = point.x - camera.x, dy = point.y - camera.y;
      const z = point.z - (this.config.world ? (camera.z ?? 0) + 1.25 : camera.height ?? 0.5);
      const forward = dx * fastCos(camera.angle) + dy * fastSin(camera.angle);
      const pitch = (camera.pitch ?? 0) * Math.PI / 180;
      const d = forward * Math.cos(pitch) + z * Math.sin(pitch);
      if (d <= 1e-3) return void 0;
      return {
        x: this.width / 2 * (1 + (-dx * fastSin(camera.angle) + dy * fastCos(camera.angle)) / (d * Math.tan(this.fov * Math.PI / 360))),
        y: (this.height >> 1) - (z * Math.cos(pitch) - forward * Math.sin(pitch)) * this.height / d
      };
    }
    pickModels(camera, things, x, y) {
      if (![x, y].every(Number.isFinite)) throw new Error("Pixel-3d pick coordinates must be finite");
      if (x < 0 || y < 0 || x >= this.width || y >= this.height) return -1;
      const W = this.width, H = this.height;
      const buffer = new Uint32Array(W * H), depth = new Float64Array(W * H);
      const eye = this.config.world ? { ...camera, height: (camera.z ?? 0) + 1.25 } : camera;
      const fov = Math.tan(this.fov * Math.PI / 360);
      let selected = -1, bestDistance = Infinity, bestDepth = Infinity;
      const radius = 8;
      things.forEach((thing, index2) => {
        if (!thing || thing.visible === false || !thing.model) return;
        const model = this.config.models?.[thing.model];
        if (!model) throw new Error(`Unknown pixel-3d model: ${thing.model}`);
        depth.fill(Infinity);
        renderModel(model, thing, eye, fastCos(camera.angle), fastSin(camera.angle), fov, W, H, buffer, depth);
        for (let py = Math.max(0, Math.floor(y - radius)); py <= Math.min(H - 1, Math.ceil(y + radius)); py++) {
          for (let px = Math.max(0, Math.floor(x - radius)); px <= Math.min(W - 1, Math.ceil(x + radius)); px++) {
            const d = depth[py * W + px], distance = Math.hypot(px + 0.5 - x, py + 0.5 - y);
            if (distance > radius || !Number.isFinite(d) || d > this.pixelDepth[py * W + px] + 1e-6) continue;
            if (distance < bestDistance || distance === bestDistance && d < bestDepth) {
              selected = index2;
              bestDistance = distance;
              bestDepth = d;
            }
          }
        }
      });
      return selected;
    }
    render(camera, things = [], weapon, flash = 0, stats, wallOverrides = [], time = 0, preparedChunks, tethers = [], lights = [], deferredLighting) {
      const W = this.width;
      const H = this.height;
      const halfH = H >> 1;
      const map = this.config.map;
      const emission = this.enhanced?.begin(W, H);
      const px = camera.x;
      const py = camera.y;
      const ang = camera.angle;
      const pitched = !this.config.world && ((camera.height ?? 0.5) !== 0.5 || (camera.pitch ?? 0) !== 0 || map.sky?.below !== void 0 || lights.length > 0);
      const freeCamera = pitched || !!this.config.world;
      const dirX = freeCamera ? Math.cos(ang * Math.PI / 180) : fastCos(ang);
      const dirY = freeCamera ? Math.sin(ang * Math.PI / 180) : fastSin(ang);
      const fovScale = Math.tan(this.fov / 2 * Math.PI / 180);
      const planeX = -dirY * fovScale;
      const planeY = dirX * fovScale;
      this.pixelDepth.fill(Infinity);
      if (!this.config.world && (tethers.length || things.some((t) => t.model && t.visible !== false))) {
        for (let y = 0; y < H; y++) {
          if (y < halfH && map.sky) continue;
          const planeHeight = y < halfH ? (map.ceilingHeight ?? 1) - 0.5 : 0.5;
          const distance = planeHeight * H / Math.abs(halfH - y - 0.5);
          this.pixelDepth.fill(distance, y * W, (y + 1) * W);
        }
      }
      const backdrop = this.config.world ? camera.backdrop : void 0;
      if (this.config.world) {
        if (backdrop) this.renderSideBackdrop(backdrop.x ?? camera.x, backdrop, fovScale, time, emission);
        renderVoxels(
          this.config.world,
          camera,
          this.config.textures,
          map.sky,
          this.fov,
          W,
          H,
          this.buffer,
          this.pixelDepth,
          time,
          preparedChunks,
          Boolean(backdrop)
        );
        this.zBuffer.fill(Infinity);
      } else if (pitched) {
        renderGrid(
          map,
          camera,
          Object.values(this.config.textures),
          wallOverrides,
          things,
          this.config.sprites,
          this.fov,
          W,
          H,
          this.buffer,
          this.pixelDepth,
          time
        );
        this.zBuffer.fill(Infinity);
      } else {
        this.renderFloorAndCeiling(px, py, dirX, dirY, planeX, planeY, time);
        this.renderWalls(px, py, dirX, dirY, planeX, planeY, wallOverrides);
      }
      const modelCamera = this.config.world ? { ...camera, height: (camera.z ?? 0) + 1.25 } : camera;
      const backdropThings = backdrop && new Set(backdrop.things);
      for (const thing of things) {
        if (thing.visible === false || !thing.model || backdropThings?.has(thing)) continue;
        const model = this.config.models?.[thing.model];
        if (!model) throw new Error(`Unknown pixel-3d model: ${thing.model}`);
        this.enhanced?.rememberGlass(thing, model);
        const haze = emission && (!this.config.world || !backdrop && thing.y < 4) ? Math.min(0.2, Math.max(
          0,
          ((thing.x - px) * dirX + (thing.y - py) * dirY - 11) * 0.025
        )) : 0;
        renderModel(
          model,
          thing,
          modelCamera,
          dirX,
          dirY,
          fovScale,
          W,
          H,
          this.buffer,
          this.pixelDepth,
          emission,
          haze,
          map.sky?.horizon
        );
      }
      for (const tether of tethers) {
        if (tether.visible === false) continue;
        const rod = tetherModel(false, packed(tether.color)), joint = tetherModel(true, packed(tether.color));
        for (const piece of tetherPieces(tether)) {
          renderModel(piece.joint ? joint : rod, piece, modelCamera, dirX, dirY, fovScale, W, H, this.buffer, this.pixelDepth);
        }
      }
      if (!this.config.world && !pitched && things && things.length > 0) {
        this.renderThings(px, py, dirX, dirY, planeX, planeY, things);
      }
      if (deferredLighting) {
        if (this.deferredColor.length !== this.buffer.length) {
          this.deferredColor = new Uint32Array(this.buffer.length);
          this.deferredOverlay = new Uint32Array(this.buffer.length);
        }
        this.deferredColor.set(this.buffer);
        const rowOrigin = this.config.world ? H / 2 : halfH;
        const enhancement = this.enhanced?.prepareDeferred(
          this.pixelDepth,
          modelCamera,
          dirX,
          dirY,
          fovScale,
          rowOrigin,
          this.config.world,
          things,
          this.config.models ?? {},
          map.sky?.horizon
        );
        this.buffer.fill(0);
        this.renderWorldTitles(camera, things, dirX, dirY, fovScale);
        if (weapon?.sprite) this.renderWeapon(weapon);
        this.deferredOverlay.set(this.buffer);
        this.buffer.fill(0);
        if (stats) this.drawHud(stats);
        deferredLighting({
          width: W,
          height: H,
          color: this.deferredColor,
          depth: this.pixelDepth,
          sceneOverlay: this.deferredOverlay,
          hud: this.buffer,
          camera: modelCamera,
          dirX,
          dirY,
          fov: fovScale,
          rowOrigin,
          lights,
          enhancement,
          outlineRadius: this.outlineRadius,
          outlineColor: this.outlineColor,
          flash,
          fade: stats?.ui?.cinema?.fade ?? 0,
          palette: this.palette
        });
        return this.buffer;
      }
      if (lights.length) {
        lightFrame(
          lights,
          this.buffer,
          this.pixelDepth,
          W,
          H,
          modelCamera,
          dirX,
          dirY,
          fovScale,
          this.config.world ? H / 2 : halfH
        );
      }
      this.enhanced?.finish(
        this.buffer,
        this.pixelDepth,
        modelCamera,
        dirX,
        dirY,
        fovScale,
        this.config.world ? H / 2 : halfH,
        this.config.world,
        things,
        this.config.models ?? {},
        map.sky?.horizon
      );
      if (this.silhouettes) this.drawSilhouettes();
      this.renderWorldTitles(camera, things, dirX, dirY, fovScale);
      if (weapon && weapon.sprite) {
        this.renderWeapon(weapon);
      }
      if (flash > 0) {
        this.applyFlash(flash);
      }
      const fade = stats?.ui?.cinema?.fade ?? 0;
      if (fade > 0) {
        const light = 1 - Math.min(1, fade);
        for (let i = 0; i < this.buffer.length; i++) {
          const c = this.buffer[i];
          this.buffer[i] = (4278190080 | Math.floor((c & 255) * light) | Math.floor((c >>> 8 & 255) * light) << 8 | Math.floor((c >>> 16 & 255) * light) << 16) >>> 0;
        }
      }
      if (stats) this.drawHud(stats);
      this.applyPalette();
      return this.buffer;
    }
    renderSideBackdrop(x, backdrop, fovScale, time, emission) {
      if (![x, backdrop.y, backdrop.z].every(Number.isFinite) || !Array.isArray(backdrop.things)) {
        throw new Error("Voxel backdrop needs a finite side camera position and a model list");
      }
      const { width, height, buffer, pixelDepth } = this;
      const sky = this.config.map.sky;
      buffer.fill(sky ? (4278190080 | sky.horizon) >>> 0 : 4281608224);
      if (sky) {
        const longitudes = Float64Array.from({ length: width }, (_, col) => Math.atan2(-1, (2 * col / width - 1) * fovScale));
        const rows2 = sky.below === void 0 ? height >> 1 : height;
        for (let row = 0; row < rows2; row++) {
          const altitude = (height / 2 - row - 0.5) / height;
          for (let col = 0; col < width; col++) {
            buffer[row * width + col] = skyPixel(sky, longitudes[col], altitude, time);
          }
        }
      }
      const camera = { x, y: backdrop.y, height: backdrop.z + 1.25 };
      for (const thing of backdrop.things) {
        if (thing.visible === false || !thing.model) continue;
        const model = this.config.models?.[thing.model];
        if (!model) throw new Error(`Unknown pixel-3d model: ${thing.model}`);
        const haze = emission ? Math.min(0.22, Math.max(0, (backdrop.y - thing.y - 10) * 0.027)) : 0;
        renderModel(model, thing, camera, 0, -1, fovScale, width, height, buffer, pixelDepth, emission, haze, sky?.horizon);
      }
      this.enhanced?.backdrop(buffer, pixelDepth);
      if (this.silhouettes) this.drawSilhouettes();
      pixelDepth.fill(Infinity);
    }
    /** Transparent HUD for the browser's model renderer. Uses the same layout and palette. */
    renderOverlay(stats) {
      this.buffer.fill(0);
      this.drawHud(stats);
      this.applyPalette(true);
    }
    drawHud(stats) {
      this.drawScale = this.hudScale;
      try {
        this.renderHUD(stats);
        stats.keyboard?.render({
          width: Math.floor(this.width / this.drawScale),
          height: Math.floor(this.height / this.drawScale),
          rect: this.rect.bind(this),
          text: this.text.bind(this)
        }, stats.ui?.theme);
      } finally {
        this.drawScale = 1;
      }
    }
    applyPalette(transparent = false) {
      const palette = this.palette;
      if (palette) {
        const pixels = this.buffer;
        for (let i = 0; i < pixels.length; i++) {
          const pixel = pixels[i];
          if (transparent && pixel === 0) continue;
          const light = (pixel & 255) * 54 + (pixel >>> 8 & 255) * 183 + (pixel >>> 16 & 255) * 19 >>> 8;
          pixels[i] = palette[light];
        }
      }
    }
    drawSilhouettes() {
      const { width, height, pixelDepth: depth, buffer } = this;
      const radius = this.outlineRadius;
      const diagonal = radius > 1 ? Math.max(1, Math.floor(radius / Math.SQRT2)) : 0;
      for (let y = 0; y < height; y++) {
        const row = y * width, above = Math.max(0, y - radius) * width, below = Math.min(height - 1, y + radius) * width;
        const upper = Math.max(0, y - diagonal) * width, lower = Math.min(height - 1, y + diagonal) * width;
        for (let x = 0; x < width; x++) {
          const i = row + x;
          let edge = Math.min(
            depth[row + Math.max(0, x - radius)],
            depth[row + Math.min(width - 1, x + radius)],
            depth[above + x],
            depth[below + x]
          );
          if (diagonal) {
            const left = Math.max(0, x - diagonal), right = Math.min(width - 1, x + diagonal);
            edge = Math.min(edge, depth[upper + left], depth[upper + right], depth[lower + left], depth[lower + right]);
          }
          if (depth[i] - edge > Math.max(0.12, edge * 0.025)) buffer[i] = this.outlineColor;
        }
      }
    }
    /** Pixel-font plaques anchored above actors, using the same projection/depth as models. */
    renderWorldTitles(camera, things, dirX, dirY, fov) {
      const eye = this.config.world ? (camera.z ?? 0) + 1.25 : camera.height ?? 0.5;
      const pitch = (camera.pitch ?? 0) * Math.PI / 180, cp = Math.cos(pitch), sp = Math.sin(pitch);
      const labels = [];
      for (const thing of things) {
        if (thing.visible === false || thing.title === void 0 || (thing.dissolve ?? 0) >= 1) continue;
        if (typeof thing.title !== "string" || !/^([\x20-\x7e]){1,48}$/.test(thing.title)) throw new Error("Thing title must contain 1-48 printable characters");
        if (thing.titleHeight !== void 0 && (!Number.isFinite(thing.titleHeight) || thing.titleHeight < 0 || thing.titleHeight > 64)) throw new Error("Thing titleHeight must be in [0, 64]");
        if (thing.titleColor !== void 0 && (!Number.isInteger(thing.titleColor) || thing.titleColor < 0 || thing.titleColor > 16777215)) throw new Error("Thing titleColor must be an RGB integer");
        if (![thing.x, thing.y, thing.z ?? 0, thing.scale ?? 1].every(Number.isFinite) || (thing.scale ?? 1) <= 0) throw new Error("Titled thing position and scale must be finite and scale positive");
        let height = 1;
        for (const block of this.config.models?.[thing.model ?? ""]?.blocks ?? []) height = Math.max(height, block.from[2] + block.size[2]);
        const z = (thing.z ?? 0) + (thing.titleHeight ?? height * (thing.scale ?? 1) + 0.4);
        const dx = thing.x - camera.x, dy = thing.y - camera.y, forward = dx * dirX + dy * dirY;
        const distance = forward * cp + (z - eye) * sp, side = -dx * dirY + dy * dirX, up = (z - eye) * cp - forward * sp;
        if (distance <= 0.1 || distance > 48) continue;
        const width = thing.title.length * 4 - 1, x = Math.round(this.width / 2 * (1 + side / (distance * fov)) - width / 2);
        const y = Math.round((this.height >> 1) - up * this.height / distance) - 5;
        if (x + width + 3 < 0 || x - 3 >= this.width || y + 7 < 0 || y - 2 >= this.height) continue;
        labels.push({ text: thing.title.toUpperCase(), x, y, distance, color: thing.titleColor ?? 10283741 });
      }
      labels.sort((a, b) => b.distance - a.distance);
      for (const label of labels) {
        const width = label.text.length * 4 - 1;
        const pixel = (x, y, color) => {
          if (x >= 0 && y >= 0 && x < this.width && y < this.height) {
            const i = y * this.width + x;
            if (label.distance < this.pixelDepth[i]) this.buffer[i] = packed(color);
          }
        };
        for (let y = -2; y < 7; y++) for (let x = -3; x < width + 3; x++) pixel(label.x + x, label.y + y, y === 6 ? 2646380 : 727844);
        for (let c = 0; c < label.text.length; c++) {
          const glyph = FONT[label.text[c]];
          if (!glyph) continue;
          for (let i = 0; i < glyph.length; i++) if (glyph[i] === "1") pixel(label.x + c * 4 + i % 3, label.y + Math.floor(i / 3), label.color);
        }
      }
    }
    rect(x, y, width, height, color) {
      const c = packed(color);
      const scale = this.drawScale;
      const left = Math.min(this.width, Math.max(0, Math.floor(x * scale)));
      const top = Math.max(0, Math.floor(y * scale));
      const right = Math.min(this.width, Math.floor((x + width) * scale));
      const bottom = Math.min(this.height, Math.floor((y + height) * scale));
      for (let row = top; row < bottom; row++) {
        this.buffer.fill(c, row * this.width + left, row * this.width + Math.max(left, right));
      }
    }
    text(str, x, y, color = 16116172, scale = 1, clip) {
      let curX = Math.floor(x);
      const curY = Math.floor(y);
      for (const char of str.toUpperCase()) {
        const glyph = FONT[char];
        if (glyph) {
          for (let p = 0; p < glyph.length; p++) {
            if (glyph[p] === "1") {
              const y2 = curY + Math.floor(p / 3) * scale, top = Math.max(y2, clip?.top ?? y2), bottom = Math.min(y2 + scale, clip?.bottom ?? y2 + scale);
              if (bottom > top) this.rect(curX + p % 3 * scale, top, scale, bottom - top, color);
            }
          }
        }
        curX += 4 * scale;
      }
    }
    renderHUD(stats) {
      const W = Math.floor(this.width / this.drawScale);
      const H = Math.floor(this.height / this.drawScale);
      if (stats.titleScene) {
        const title = stats.titleScene;
        const scale = Math.max(1, Math.min(4, Math.floor((W - 32) / (title.heading.length * 4))));
        const left = Math.floor((W - (title.heading.length * 4 - 1) * scale) / 2);
        const top = Math.floor(H * 0.18);
        const pulse = 0.6 + 0.4 * Math.sin((stats.presentationTime ?? 0) * 2);
        for (const [radius, color] of [[3, 1060157], [2, 1594219], [1, 3316907]]) {
          for (const [ox, oy] of [[-radius, 0], [radius, 0], [0, -radius], [0, radius]]) {
            this.text(title.heading, left + ox, top + oy, color, scale);
          }
        }
        const channel = Math.floor(205 + 50 * pulse);
        this.text(title.heading, left, top, channel << 16 | 65535, scale);
        const centered = (text, y, color) => this.text(
          text,
          Math.max(4, Math.floor((W - text.length * 4) / 2)),
          y,
          color
        );
        centered(title.subtitle, top + 5 * scale + 12, 10340050);
        this.rect(0, H - 23, W, 23, 528152);
        centered(title.prompt, H - 15, 10873068);
        if (stats.ui?.panel) {
          const canvas = this.drawScale === 1 ? this : {
            width: W,
            height: H,
            rect: this.rect.bind(this),
            text: this.text.bind(this)
          };
          renderHud(canvas, { ...stats.ui, style: "floating", heading: "", detail: "", objective: "", prompt: "" }, stats.status || "title", false, this.config.sprites);
        }
        return;
      }
      if (stats.ui) {
        const canvas = this.drawScale === 1 ? this : {
          width: W,
          height: H,
          rect: this.rect.bind(this),
          text: this.text.bind(this)
        };
        renderHud(canvas, stats.ui, stats.status || "playing", stats.paused || false, this.config.sprites);
        return;
      }
      if (stats.presentation) {
        const p = stats.presentation;
        this.rect(0, 0, W, 10, 658446);
        this.text(stats.hudText || p.title, 6, 2, 16174148);
        if (stats.status !== "playing") {
          const bx = 18, by = 24;
          this.rect(bx, by, W - 36, H - 48, 1053212);
          this.rect(bx, by, W - 36, 2, 11703392);
          const title = stats.status === "won" ? p.victory : stats.status === "gameover" ? p.defeat : p.title;
          this.text(title, bx + 12, by + 14, 16174148, 2);
          this.text(p.subtitle, bx + 12, by + 34, 10532551);
          p.instructions.forEach((line, i) => this.text(line, bx + 12, by + 52 + i * 13, 14999764));
          this.text("ENTER / CLICK: BEGIN A NEW RUN", bx + 12, H - 44, 6728260);
        }
        const message = stats.message || p.objective;
        this.rect(0, H - 12, W, 12, 658446);
        this.text(message, 6, H - 9, 14999764);
        return;
      }
    }
    renderFloorAndCeiling(px, py, dirX, dirY, planeX, planeY, time) {
      const W = this.width;
      const H = this.height;
      const halfH = H >> 1;
      const map = this.config.map;
      const floorIsTex = typeof map.floor === "object" && map.floor !== null;
      const ceilIsTex = typeof map.ceiling === "object" && map.ceiling !== null;
      const floorColor = !floorIsTex ? typeof map.floor === "number" ? (map.floor & 4278190080) === 0 ? (4278190080 | map.floor) >>> 0 : map.floor >>> 0 : 4281545523 : 0;
      const ceilColor = !ceilIsTex ? typeof map.ceiling === "number" ? (map.ceiling & 4278190080) === 0 ? (4278190080 | map.ceiling) >>> 0 : map.ceiling >>> 0 : 4279900698 : 0;
      if (!floorIsTex && !ceilIsTex && !map.sky) {
        for (let y = 0; y < halfH; y++) {
          this.buffer.fill(ceilColor, y * W, (y + 1) * W);
        }
        for (let y = halfH; y < H; y++) {
          this.buffer.fill(floorColor, y * W, (y + 1) * W);
        }
        return;
      }
      const floorTex = floorIsTex ? map.floor : null;
      const ceilTex = ceilIsTex ? map.ceiling : null;
      this.buffer.fill(ceilColor, 0, halfH * W);
      this.buffer.fill(floorColor, halfH * W);
      if (map.sky) {
        for (let x = 0; x < W; x++) {
          const cx = 2 * x / W - 1;
          const longitude = Math.atan2(dirY + planeY * cx, dirX + planeX * cx);
          for (let y = 0; y < halfH; y++) {
            this.buffer[y * W + x] = skyPixel(map.sky, longitude, (halfH - y) / halfH, time);
          }
        }
      }
      for (let y = halfH; y < H; y++) {
        const p = y - halfH + 0.5;
        const posZ = 0.5 * H;
        const rowDistance = posZ / p;
        const rowFloorIdx = y * W;
        const rowCeilIdx = (H - y - 1) * W;
        for (let x = 0; x < W; x++) {
          const cx = 2 * x / W - 1;
          const floorX = px + rowDistance * (dirX + planeX * cx);
          const floorY = py + rowDistance * (dirY + planeY * cx);
          if (floorTex) {
            const tx = Math.floor(floorX * floorTex.width) & floorTex.width - 1;
            const ty = Math.floor(floorY * floorTex.height) & floorTex.height - 1;
            this.buffer[rowFloorIdx + x] = floorTex.pixels[ty * floorTex.width + tx];
          } else {
            this.buffer[rowFloorIdx + x] = floorColor;
          }
          if (!map.sky && ceilTex) {
            const ceilingDistance = ((map.ceilingHeight ?? 1) - 0.5) * H / p;
            const ceilingX = px + ceilingDistance * (dirX + planeX * cx);
            const ceilingY = py + ceilingDistance * (dirY + planeY * cx);
            const tx = Math.floor(ceilingX * ceilTex.width) & ceilTex.width - 1;
            const ty = Math.floor(ceilingY * ceilTex.height) & ceilTex.height - 1;
            this.buffer[rowCeilIdx + x] = ceilTex.pixels[ty * ceilTex.width + tx];
          } else if (!map.sky) {
            this.buffer[rowCeilIdx + x] = ceilColor;
          }
        }
      }
    }
    renderWalls(px, py, dirX, dirY, planeX, planeY, wallOverrides) {
      const W = this.width;
      const H = this.height;
      const halfH = H >> 1;
      const map = this.config.map;
      const textureList = Object.values(this.config.textures);
      for (let x = 0; x < W; x++) {
        const cameraX = 2 * x / W - 1;
        const rayDirX = dirX + planeX * cameraX;
        const rayDirY = dirY + planeY * cameraX;
        let mapX = Math.floor(px);
        let mapY = Math.floor(py);
        const deltaDistX = Math.abs(1 / (rayDirX === 0 ? 1e-6 : rayDirX));
        const deltaDistY = Math.abs(1 / (rayDirY === 0 ? 1e-6 : rayDirY));
        let stepX;
        let stepY;
        let sideDistX;
        let sideDistY;
        if (rayDirX < 0) {
          stepX = -1;
          sideDistX = (px - mapX) * deltaDistX;
        } else {
          stepX = 1;
          sideDistX = (mapX + 1 - px) * deltaDistX;
        }
        if (rayDirY < 0) {
          stepY = -1;
          sideDistY = (py - mapY) * deltaDistY;
        } else {
          stepY = 1;
          sideDistY = (mapY + 1 - py) * deltaDistY;
        }
        let hit = 0;
        let side = 0;
        while (hit === 0) {
          if (sideDistX < sideDistY) {
            sideDistX += deltaDistX;
            mapX += stepX;
            side = 0;
          } else {
            sideDistY += deltaDistY;
            mapY += stepY;
            side = 1;
          }
          if (mapX < 0 || mapX >= map.width || mapY < 0 || mapY >= map.height) {
            hit = 1;
            break;
          }
          const cell = map.grid[mapY * map.width + mapX];
          if (cell > 0) {
            hit = cell;
          }
        }
        let perpWallDist;
        if (side === 0) {
          perpWallDist = sideDistX - deltaDistX;
        } else {
          perpWallDist = sideDistY - deltaDistY;
        }
        if (perpWallDist < 1e-3) perpWallDist = 1e-3;
        this.zBuffer[x] = perpWallDist;
        const lineHeight = Math.floor(H / perpWallDist);
        const drawStart = Math.max(0, Math.floor(-lineHeight * ((map.ceilingHeight ?? 1) - 0.5) + halfH));
        const drawEnd = Math.min(H - 1, Math.floor(lineHeight / 2 + halfH));
        const override = wallOverrides.find((tile) => tile.x === mapX && tile.y === mapY);
        const tex = (override ? textureList[override.texture] : void 0) || textureList[(hit - 1) % textureList.length] || textureList[0];
        if (!tex) continue;
        let wallX;
        if (side === 0) {
          wallX = py + perpWallDist * rayDirY;
        } else {
          wallX = px + perpWallDist * rayDirX;
        }
        wallX -= Math.floor(wallX);
        let texX = Math.floor(wallX * tex.width);
        if (side === 0 && rayDirX > 0) texX = tex.width - texX - 1;
        if (side === 1 && rayDirY < 0) texX = tex.width - texX - 1;
        texX = Math.max(0, Math.min(tex.width - 1, texX));
        const step = tex.height / lineHeight;
        const originalStart = Math.max(0, Math.floor(-lineHeight / 2 + halfH));
        let texPos = (drawStart - halfH + lineHeight / 2) * step;
        for (let y = drawStart; y <= drawEnd; y++) {
          if (y === originalStart) texPos = (originalStart - halfH + lineHeight / 2) * step;
          const texY = y < originalStart ? (Math.floor(texPos) % tex.height + tex.height) % tex.height : Math.min(tex.height - 1, Math.max(0, Math.floor(texPos)));
          texPos += step;
          let color = tex.pixels[texY * tex.width + texX] ?? 4278190080;
          if (side === 1) {
            const r = Math.floor((color & 255) * 0.75);
            const g = Math.floor((color >> 8 & 255) * 0.75);
            const b = Math.floor((color >> 16 & 255) * 0.75);
            color = (4278190080 | b << 16 | g << 8 | r) >>> 0;
          }
          this.buffer[y * W + x] = color;
          this.pixelDepth[y * W + x] = perpWallDist;
        }
      }
    }
    renderThings(px, py, dirX, dirY, planeX, planeY, things) {
      const W = this.width;
      const H = this.height;
      const halfH = H >> 1;
      const sorted = things.filter((t) => t.visible !== false).map((t) => ({
        ...t,
        dist: (px - t.x) * (px - t.x) + (py - t.y) * (py - t.y)
      })).sort((a, b) => b.dist - a.dist);
      const invDet = 1 / (planeX * dirY - dirX * planeY);
      for (const thing of sorted) {
        if (thing.model || !thing.sprite) continue;
        const sprite = this.config.sprites[thing.sprite];
        if (!sprite) continue;
        const spriteX = thing.x - px;
        const spriteY = thing.y - py;
        const transformX = invDet * (dirY * spriteX - dirX * spriteY);
        const transformY = invDet * (-planeY * spriteX + planeX * spriteY);
        if (transformY <= 0.1) continue;
        const spriteScreenX = Math.floor(W / 2 * (1 + transformX / transformY));
        const scale = thing.scale || 1;
        const spriteH = Math.abs(Math.floor(H / transformY * scale));
        const spriteW = Math.abs(Math.floor(H / transformY * scale * (sprite.width / sprite.height)));
        const drawStartY = Math.max(0, Math.floor(-spriteH / 2 + halfH));
        const drawEndY = Math.min(H - 1, Math.floor(spriteH / 2 + halfH));
        const drawStartX = Math.max(0, Math.floor(-spriteW / 2 + spriteScreenX));
        const drawEndX = Math.min(W - 1, Math.floor(spriteW / 2 + spriteScreenX));
        for (let stripe = drawStartX; stripe <= drawEndX; stripe++) {
          if (transformY < this.zBuffer[stripe]) {
            const texX = Math.floor((stripe - (-spriteW / 2 + spriteScreenX)) * sprite.width / spriteW);
            if (texX < 0 || texX >= sprite.width) continue;
            for (let y = drawStartY; y <= drawEndY; y++) {
              const d = y - halfH + spriteH / 2;
              const texY = Math.floor(d * sprite.height / spriteH);
              if (texY < 0 || texY >= sprite.height) continue;
              const colorIdx = sprite.pixels[texY * sprite.width + texX];
              const color = sprite.colors[colorIdx];
              if (color !== null && color !== void 0 && transformY < this.pixelDepth[y * W + stripe]) {
                this.buffer[y * W + stripe] = packed(color);
              }
            }
          }
        }
      }
    }
    renderWeapon(weapon) {
      const sprite = this.config.sprites[weapon.sprite];
      if (!sprite) return;
      const W = this.width;
      const H = this.height;
      const scale = 2.5;
      const renderW = Math.floor(sprite.width * scale);
      const renderH = Math.floor(sprite.height * scale);
      const bobOffset = weapon.bob ? Math.sin(weapon.bob) * 4 : 0;
      const startX = Math.floor(W / 2 - renderW / 2 + (weapon.x || 0));
      const startY = Math.floor(H - renderH + (weapon.y || 0) + bobOffset);
      for (let sy = 0; sy < renderH; sy++) {
        const destY = startY + sy;
        if (destY < 0 || destY >= H) continue;
        const texY = Math.floor(sy * sprite.height / renderH);
        for (let sx = 0; sx < renderW; sx++) {
          const destX = startX + sx;
          if (destX < 0 || destX >= W) continue;
          const texX = Math.floor(sx * sprite.width / renderW);
          const colorIdx = sprite.pixels[texY * sprite.width + texX];
          const color = sprite.colors[colorIdx];
          if (color !== null && color !== void 0) {
            this.buffer[destY * W + destX] = packed(color);
          }
        }
      }
    }
    applyFlash(amount) {
      const intensity = Math.min(1, amount * 0.12);
      const W = this.width;
      const H = this.height;
      for (let i = 0; i < W * H; i++) {
        const c = this.buffer[i];
        let r = c & 255;
        let g = c >> 8 & 255;
        let b = c >> 16 & 255;
        r = Math.min(255, r + Math.floor(180 * intensity));
        g = Math.max(0, g - Math.floor(50 * intensity));
        b = Math.max(0, b - Math.floor(50 * intensity));
        this.buffer[i] = (4278190080 | b << 16 | g << 8 | r) >>> 0;
      }
    }
  };

  // src/pixel3d/animation.ts
  function normalizeFrame(frame, fallbackKind) {
    if (typeof frame === "string") {
      return {
        model: fallbackKind === "sprite" ? void 0 : frame,
        sprite: fallbackKind === "sprite" ? frame : void 0,
        x: 0,
        y: 0,
        z: 0,
        angle: 0,
        pitch: 0,
        scale: 1,
        dissolve: 0
      };
    }
    return {
      model: frame.model,
      sprite: frame.sprite,
      x: frame.x ?? 0,
      y: frame.y ?? 0,
      z: frame.z ?? 0,
      angle: frame.angle ?? 0,
      pitch: frame.pitch ?? 0,
      scale: frame.scale ?? 1,
      dissolve: frame.dissolve ?? 0
    };
  }
  function sampleAnimation3D(clip, elapsedSeconds, fallbackKind) {
    const count = clip.frames.length;
    if (count === 0) {
      return { frameIndex: 0, x: 0, y: 0, z: 0, angle: 0, pitch: 0, scale: 1, dissolve: 0 };
    }
    if (count === 1) {
      const f = normalizeFrame(clip.frames[0], fallbackKind);
      return {
        frameIndex: 0,
        model: f.model,
        sprite: f.sprite,
        x: f.x,
        y: f.y,
        z: f.z,
        angle: f.angle,
        pitch: f.pitch,
        scale: f.scale,
        dissolve: f.dissolve
      };
    }
    const fps = Number.isFinite(clip.fps) && clip.fps > 0 ? Math.min(60, clip.fps) : 8;
    const raw = Math.max(0, Number.isFinite(elapsedSeconds) ? elapsedSeconds : 0) * fps;
    const mode = clip.mode ?? "loop";
    let idxA = 0;
    let idxB = 0;
    let t = 0;
    if (mode === "once") {
      const clamped = Math.min(raw, count - 1);
      idxA = Math.floor(clamped);
      idxB = Math.min(count - 1, idxA + 1);
      t = clamped - idxA;
    } else if (mode === "pingpong") {
      const span = (count - 1) * 2;
      const pos = raw % span;
      const folded = pos <= count - 1 ? pos : span - pos;
      const lo = Math.floor(folded);
      if (pos <= count - 1) {
        idxA = lo;
        idxB = Math.min(count - 1, lo + 1);
        t = folded - lo;
      } else {
        const hi = Math.min(count - 1, Math.ceil(folded));
        t = hi - folded;
        idxA = hi;
        idxB = Math.max(0, hi - 1);
      }
    } else {
      const wrapped = raw % count;
      idxA = Math.floor(wrapped);
      idxB = (idxA + 1) % count;
      t = wrapped - idxA;
    }
    const a = normalizeFrame(clip.frames[idxA], fallbackKind);
    const b = normalizeFrame(clip.frames[idxB], fallbackKind);
    const mix2 = clip.interpolate ? t : 0;
    return {
      frameIndex: idxA,
      model: a.model,
      sprite: a.sprite,
      x: a.x + (b.x - a.x) * mix2,
      y: a.y + (b.y - a.y) * mix2,
      z: a.z + (b.z - a.z) * mix2,
      angle: a.angle + (b.angle - a.angle) * mix2,
      pitch: a.pitch + (b.pitch - a.pitch) * mix2,
      scale: Math.max(0.05, a.scale + (b.scale - a.scale) * mix2),
      dissolve: Math.min(1, Math.max(0, a.dissolve + (b.dissolve - a.dissolve) * mix2))
    };
  }
  function resolveAnimatedThing(thing, animations, ticks, tickRate) {
    if (!thing || thing.visible === false) return thing;
    let clip;
    let fallbackKind;
    if (typeof thing.animation === "string" && thing.animation.length > 0) {
      clip = animations?.[thing.animation];
      if (!clip) {
        throw new Error(`Unknown pixel-3d animation: ${thing.animation}`);
      }
    } else if (typeof thing.model === "string" && animations?.[thing.model]) {
      clip = animations[thing.model];
      fallbackKind = "model";
    } else if (typeof thing.sprite === "string" && animations?.[thing.sprite]) {
      clip = animations[thing.sprite];
      fallbackKind = "sprite";
    } else {
      return thing;
    }
    let elapsed;
    if (thing.anim_time !== void 0) {
      if (!Number.isFinite(thing.anim_time) || thing.anim_time < 0) {
        throw new Error("Pixel-3d anim_time must be a non-negative finite number");
      }
      elapsed = thing.anim_time;
    } else {
      const startTick = thing.anim_start ?? 0;
      const speed = thing.anim_speed ?? 1;
      if (!Number.isFinite(startTick)) {
        throw new Error("Pixel-3d anim_start must be finite");
      }
      if (!Number.isFinite(speed) || speed < 0) {
        throw new Error("Pixel-3d anim_speed must be a non-negative finite number");
      }
      elapsed = Math.max(0, (ticks - startTick) / tickRate) * speed;
    }
    const pose = sampleAnimation3D(clip, elapsed, fallbackKind);
    const baseAngle = thing.angle ?? 0;
    const baseScale = thing.scale ?? 1;
    const cosA = fastCos(baseAngle);
    const sinA = fastSin(baseAngle);
    const resolved = {
      ...thing,
      x: thing.x + (pose.x * cosA - pose.y * sinA) * baseScale,
      y: thing.y + (pose.x * sinA + pose.y * cosA) * baseScale,
      z: (thing.z ?? 0) + pose.z * baseScale,
      angle: baseAngle + pose.angle,
      pitch: (thing.pitch ?? 0) + pose.pitch,
      scale: baseScale * pose.scale,
      dissolve: Math.min(1, Math.max(thing.dissolve ?? 0, pose.dissolve))
    };
    if (pose.model) {
      resolved.model = pose.model;
      delete resolved.sprite;
    } else if (pose.sprite) {
      resolved.sprite = pose.sprite;
      delete resolved.model;
    }
    return resolved;
  }

  // src/pixel3d/camera.ts
  function sampleCamera(track, seconds) {
    const points = track.points, n = points.length;
    const progress = track.loop ? (seconds / track.duration % 1 + 1) % 1 : Math.max(0, Math.min(1, seconds / track.duration));
    const at = progress * (track.loop ? n : n - 1);
    const segment = Math.min(Math.floor(at), track.loop ? n - 1 : n - 2), t = at - segment;
    const point = (i) => points[track.loop ? (i + n) % n : Math.max(0, Math.min(n - 1, i))];
    const result = {};
    for (const key2 of ["x", "y", "height", "angle", "pitch"]) {
      const values = [-1, 0, 1, 2].map((i) => point(segment + i)[key2] ?? (key2 === "height" ? 0.5 : 0));
      if (key2 === "angle") {
        for (let i = 1; i < 4; i++) values[i] = values[i - 1] + ((values[i] - values[i - 1] + 540) % 360 + 360) % 360 - 180;
      }
      const [a, b, c, d] = values;
      result[key2] = 0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (-a + 3 * b - 3 * c + d) * t * t * t);
    }
    result.height = Math.max(0.05, result.height);
    result.pitch = Math.max(-85, Math.min(85, result.pitch));
    return result;
  }

  // src/pixel3d/engine.ts
  var Pixel3DEngine = class {
    constructor(config, options) {
      this.config = config;
      this.keyboard = new OnScreenKeyboard();
      this.hudPadHeld = /* @__PURE__ */ new Set();
      this.calloutFocus = 0;
      this.uiFullscreen = false;
      this._paused = false;
      this._muted = false;
      this.frameRevision = 0;
      this.presentedRevision = -1;
      this.ticks = 0;
      this.presentationTicks = 0;
      this.wasTitle = false;
      this.currentMapName = "";
      this.modelRadius = 0;
      if (config.renderRadius !== void 0 && (!Number.isFinite(config.renderRadius) || config.renderRadius <= 0 || config.renderRadius > 4096)) throw new Error("renderRadius must be in (0, 4096]");
      for (const model of Object.values(config.models ?? {})) for (const block of model.blocks) {
        this.modelRadius = Math.max(this.modelRadius, Math.hypot(...block.from.map((v, i) => Math.max(Math.abs(v), Math.abs(v + block.size[i])))));
      }
      for (const sprite of Object.values(config.sprites)) this.modelRadius = Math.max(this.modelRadius, Math.hypot(sprite.width / sprite.height / 2, 0.5));
      if (typeof window === "undefined") {
        Object.assign(globalThis, { window: globalThis });
      }
      this.raycaster = new Raycaster3D({
        fov: config.fov,
        outline: config.outline,
        outlineColor: config.outlineColor,
        width: config.width,
        height: config.height,
        textures: config.textures,
        sprites: config.sprites,
        models: config.models,
        map: config.map
      });
      Object.assign(globalThis, {
        __RuneSpatialMaps: config.maps || {},
        __RuneSideMaps: config.sideMaps || {}
      });
      const spatialMap = {
        width: config.map.width,
        height: config.map.height,
        grid: config.map.grid
      };
      setActiveMap(spatialMap);
      this.app = createLogicApp(function() {
        this.computeDerived();
      });
      this.context = {
        ...options,
        app: this.app,
        isRendering: false,
        compactScopes: true,
        memorySubscriptions: {},
        initialState: JSON.parse(JSON.stringify(options.stateJson)),
        loadedChunks: {},
        loadingChunks: {},
        navigator: null
      };
      this.app.state = JSON.parse(JSON.stringify(options.stateJson));
      if (config.controls) this.controls = new GameControls(config.controls, this);
      configureAudioHost({
        syncPage: false,
        deferPlayback: typeof document !== "undefined"
      });
      registerSounds(options.sounds);
      registerMusic(options.music);
      if (config.persistence) {
        this.save = new GameSave(config.persistence);
        this.app.state[config.persistence.state] = this.save.load(
          this.app.state[config.persistence.state]
        );
      }
      withContext(this.context, () => {
        if (options.actionDefinitions.initialize) {
          this.app.invokeAction("initialize", []);
        }
        this.app.computeDerived();
      });
      this.syncScene();
      this.persist();
    }
    consumeUiFullscreen() {
      const requested = this.uiFullscreen;
      this.uiFullscreen = false;
      return requested;
    }
    keyboardHud() {
      const state = this.app.state;
      const field2 = this.paused && this.config.pauseUi && state.status === "playing" ? this.config.pauseUi : this.config.ui;
      return field2 ? validateHud(state[field2], this.config.sprites) : void 0;
    }
    keyboardKey(key2, down, repeat = false) {
      this.keyboard.sync(this.keyboardHud()?.keyboard);
      const handled = this.keyboard.physical(key2, down, repeat, (a, args) => this.activate(a, args));
      if (handled) {
        this.controls?.clear(true);
        this.invalidateFrame();
      }
      return handled;
    }
    keyboardControlEvent(event) {
      const hud = this.keyboardHud();
      if (!hud?.keyboard) {
        if (event.device === "gamepad" && (hud?.callout || hud?.grid?.layout === "sidebar")) return true;
        return event.device === "keyboard" ? this.hudKey(event.code, Boolean(event.value), event.repeat) : false;
      }
      if (event.device !== "keyboard") return true;
      const key2 = event.code.startsWith("Key") ? this.keyboard.pressed.has("SHIFT") ? event.code.slice(3) : event.code.slice(3).toLowerCase() : event.code.startsWith("Digit") ? event.code.slice(5) : event.code === "Space" ? " " : event.code.startsWith("Shift") ? "Shift" : event.code;
      return this.keyboardKey(key2, Boolean(event.value), event.repeat);
    }
    hudKey(code, down, repeat = false) {
      const hud = this.keyboardHud();
      if (hud?.callout && ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Enter", "Space", "Escape", "Backspace"].includes(code)) {
        const count = hud.callout.actions.length;
        if (down) {
          if (code.startsWith("Arrow") && count) this.calloutFocus = (this.calloutFocus + (code === "ArrowLeft" || code === "ArrowUp" ? -1 : 1) + count) % count;
          else if (!repeat && ["Enter", "Space"].includes(code) && count) this.activate(hud.callout.actions[this.calloutFocus % count].action);
          else if (!repeat && hud.callout.dismissAction) this.activate(hud.callout.dismissAction);
        }
        this.controls?.clear(true);
        this.invalidateFrame();
        return true;
      }
      if (hud?.grid?.layout === "sidebar") {
        const grid = hud.grid;
        if (down && ["ArrowUp", "ArrowDown"].includes(code) && grid.moveAction) this.activate(grid.moveAction, [code === "ArrowUp" ? -1 : 1]);
        else if (down && !repeat && ["Enter", "Space"].includes(code) && grid.moveAction) {
          const item = grid.items.find((i) => i.selected && !i.disabled);
          if (item?.action) {
            if (grid.closeOnActivate && grid.dismissAction) this.activate(grid.dismissAction);
            if (item.action === "host.fullscreen") this.uiFullscreen = true;
            else if (item.action === "host.mute") this.muted = !this.muted;
            else this.activate(item.action, item.args ?? []);
          }
        } else if (down && !repeat && ["Escape", "Backspace"].includes(code) && grid.dismissAction) this.activate(grid.dismissAction);
        else return false;
        this.controls?.clear(true);
        return true;
      }
      return false;
    }
    keyboardPads(pads) {
      const hud = this.keyboardHud();
      this.keyboard.sync(hud?.keyboard);
      if (!hud?.keyboard) return false;
      this.keyboard.controller(pads, (a, args) => this.activate(a, args));
      if (!this.keyboardHud()?.keyboard) {
        this.hudPadHeld = new Set(pads.flatMap((p) => p ? p.buttons.flatMap((b, i) => b.value > 0.5 ? [`${p.index}:${i}`] : []) : []));
      }
      this.invalidateFrame();
      return true;
    }
    hudPads(pads) {
      if (this.keyboardPads(pads)) return true;
      const hud = this.keyboardHud();
      if (!hud?.callout && hud?.grid?.layout !== "sidebar") {
        this.hudPadHeld.clear();
        return false;
      }
      this.controls?.clear(true);
      const held = /* @__PURE__ */ new Set();
      for (const pad of pads) {
        if (!pad) continue;
        for (const button of [12, 13, 14, 15, 0, 1]) {
          if ((pad.buttons[button]?.value ?? 0) <= 0.5) continue;
          const id = `${pad.index}:${button}`;
          held.add(id);
          if (this.hudPadHeld.has(id)) continue;
          if (hud.callout) {
            const count = hud.callout.actions.length;
            if (button >= 12 && count) this.calloutFocus = (this.calloutFocus + (button === 12 || button === 14 ? -1 : 1) + count) % count;
            if (button === 0 && count) this.activate(hud.callout.actions[this.calloutFocus % count].action);
            if (button === 1 && count) this.activate(hud.callout.actions[count - 1].action);
          } else if (hud.grid) {
            if (button >= 12 && hud.grid.moveAction) this.activate(hud.grid.moveAction, [button === 12 || button === 14 ? -1 : 1]);
            if (button === 0) {
              const item = hud.grid.items.find((i) => i.selected && !i.disabled);
              if (item?.action) {
                if (hud.grid.closeOnActivate && hud.grid.dismissAction) this.activate(hud.grid.dismissAction);
                if (item.action === "host.fullscreen") this.uiFullscreen = true;
                else if (item.action === "host.mute") this.muted = !this.muted;
                else this.activate(item.action, item.args ?? []);
              }
            }
            if (button === 1 && hud.grid.dismissAction) this.activate(hud.grid.dismissAction);
          }
        }
      }
      this.hudPadHeld = held;
      if (this.keyboardHud()?.keyboard) {
        this.keyboard.sync(this.keyboardHud()?.keyboard);
        this.keyboard.seedController(held);
      }
      this.invalidateFrame();
      return true;
    }
    /** Hosts can reuse the last pixels between simulation ticks. */
    invalidateFrame() {
      this.frameRevision++;
    }
    /** Browser presentation may fit a wider screen without changing game rules. */
    resizeViewport(width, height, hudScale = 1) {
      if (this.raycaster.resize(width, height, hudScale)) this.invalidateFrame();
    }
    frameIfChanged() {
      return this.presentIfChanged(() => {
        this.frame();
      }) ? this.raycaster.buffer : null;
    }
    presentIfChanged(draw) {
      if (this.presentedRevision === this.frameRevision) return false;
      draw();
      this.presentedRevision = this.frameRevision;
      return true;
    }
    get paused() {
      return this._paused;
    }
    set paused(value) {
      if (value === this._paused) return;
      if (value) this.flushSave();
      this._paused = value;
      this.invalidateFrame();
      if (value) pauseMusic();
      setAudioMuted(this._muted || value);
      if (!value) resumeMusic();
    }
    get muted() {
      return this._muted;
    }
    set muted(value) {
      this._muted = value;
      setAudioMuted(value || this._paused);
    }
    get audioState() {
      return audioSync.getSnapshot();
    }
    /** The desktop host shares this renderer for features beyond its fixed-eye rasterizer. */
    get usesSharedRenderer() {
      if (this.config.tethers?.length) return true;
      const hud = this.config.ui ? this.app.state[this.config.ui] : void 0;
      if (hud?.map || hud?.countdown !== void 0 || hud?.theme || hud?.keyboard || hud?.buttons || hud?.callout || hud?.grid?.layout === "sidebar") return true;
      const pauseHud = this.config.pauseUi ? this.app.state[this.config.pauseUi] : void 0;
      if (pauseHud?.map || pauseHud?.theme || pauseHud?.keyboard || pauseHud?.buttons || pauseHud?.callout || pauseHud?.grid?.layout === "sidebar") return true;
      const map = this.config.maps?.[this.currentMapName] ?? this.config.map;
      if (map.sky?.below !== void 0) return true;
      if (this.config.world || this.config.cameraTrack || this.config.titleScene && this.app.state.status === "title" || this.config.fov !== void 0 && this.config.fov !== 66) return true;
      const camera = this.config.camera.split(".").reduce((v, key2) => v?.[key2], this.app.state);
      return !!camera && ((camera.height ?? 0.5) !== 0.5 || (camera.pitch ?? 0) !== 0);
    }
    get saveStatus() {
      return this.save?.status;
    }
    start() {
      this.invalidateFrame();
      stopMusic();
      this._paused = false;
      setAudioMuted(this._muted);
      this.ticks = 0;
      this.presentationTicks = 0;
      withContext(this.context, () => {
        this.app.invokeAction("start", []);
        this.app.computeDerived();
      });
      this.syncScene();
      this.persist();
    }
    step(input = {}) {
      if (input.start) {
        this.start();
        return;
      }
      if (this.paused) return;
      this.invalidateFrame();
      withContext(this.context, () => withEntityQueries(() => {
        const music = this.audioState;
        this.app.invokeAction("tick", [input, { track: music.track, playing: music.isPlaying }]);
        this.app.computeDerived();
      }));
      this.ticks++;
      this.syncScene();
      if (this.wasTitle) this.presentationTicks++;
      this.persist(false);
    }
    syncScene() {
      const state = this.app.state;
      const title = state.status === "title";
      if (title && !this.wasTitle) this.presentationTicks = 0;
      this.wasTitle = title;
      if (state.level_map && state.level_map !== this.currentMapName && this.config.maps?.[state.level_map]) {
        this.currentMapName = state.level_map;
        const newMap = this.config.maps[state.level_map];
        this.raycaster.setMap(newMap);
        setActiveMap({
          width: newMap.width,
          height: newMap.height,
          grid: newMap.grid
        });
      }
    }
    flushSave() {
      this.persist();
    }
    persist(immediate = true) {
      this.save?.persist(this.app.state, immediate);
    }
    hasAction(action) {
      return Boolean(this.context.actionDefinitions[action]);
    }
    invoke(action, args = []) {
      this.invalidateFrame();
      if (action === "host.mute") {
        this.muted = !this.muted;
        return;
      }
      if (action === "resume_game" || action === "host.resume" || action === "restart_current_stage") {
        this.paused = false;
      }
      if (action === this.config.restartAction) {
        if (this.app.state.status === "playing" && !this.paused) return;
        this.paused = false;
        this.ticks = 0;
      }
      if (action === "start") {
        this.start();
        return;
      }
      setAudioMuted(this._muted || this._paused);
      withContext(this.context, () => {
        this.app.invokeAction(action, args);
        this.app.computeDerived();
      });
      if (this._paused && this.app.state.status !== "playing") {
        this._paused = false;
        setAudioMuted(this._muted);
        resumeMusic();
      } else if (this._paused) {
        pauseMusic();
      }
      this.syncScene();
      this.persist();
    }
    activate(action, args = []) {
      if (this.config.menuSounds?.confirm) {
        playSound(this.config.menuSounds.confirm);
      }
      this.invoke(action, args);
    }
    pickThing(path, x, y) {
      if (!this.config.things?.includes(path)) throw new Error("data-pixel-pick must name a declared Scene things array");
      const value = path.split(".").reduce((v, key2) => v && typeof v === "object" ? Reflect.get(v, key2) : void 0, this.app.state);
      if (!Array.isArray(value)) throw new Error("data-pixel-pick must reference an array");
      const stats = this.renderState();
      this.frame();
      const animTicks = stats.title_scene ? this.presentationTicks : this.ticks;
      const resolved = value.map(
        (item) => resolveAnimatedThing(item, this.config.animations, animTicks, this.config.tickRate)
      );
      return this.raycaster.pickModels(stats.camera, resolved, x, y);
    }
    renderState() {
      const state = this.app.state;
      const titleScene = state.status === "title" ? this.config.titleScene : void 0;
      this.raycaster.config.world = !titleScene && this.config.world ? validateWorld(state[this.config.world]) : void 0;
      this.raycaster.setMap(titleScene?.map ?? (this.config.maps?.[this.currentMapName] || this.config.map));
      const authoredFov = titleScene?.fov ?? this.config.fov ?? 66;
      const aspectScale = this.raycaster.width * this.config.height / (this.raycaster.height * this.config.width);
      this.raycaster.fov = aspectScale === 1 ? authoredFov : Math.atan(Math.tan(authoredFov * Math.PI / 360) * aspectScale) * 360 / Math.PI;
      const presentationTime = this.presentationTicks / this.config.tickRate;
      const camVal = this.config.camera.split(".").reduce((v, k) => v?.[k], state);
      const track = titleScene?.camera ?? this.config.cameraTrack;
      const camera = track ? sampleCamera(track, titleScene ? presentationTime : this.ticks / this.config.tickRate) : camVal || { x: 2.5, y: 2.5, angle: 0 };
      let things = [];
      const radius = this.config.renderRadius ?? this.raycaster.config.world?.renderDistance;
      const origin = { x: camera.x, y: camera.y, z: camera.z ?? camera.height ?? 0 };
      const thingPaths = titleScene?.things ?? this.config.things;
      if (thingPaths) {
        for (const path of thingPaths) {
          const val = path.split(".").reduce((v, k) => v?.[k], state);
          if (Array.isArray(val)) {
            const local2 = radius === void 0 ? val : nearbyForRender(val, origin, radius + 2, this.modelRadius);
            for (const thing of local2) things.push(thing);
          } else if (val && typeof val === "object" && typeof val.x === "number" && typeof val.y === "number" && (typeof val.sprite === "string" || typeof val.model === "string" || typeof val.animation === "string")) {
            if (radius === void 0 || Math.hypot(val.x - origin.x, val.y - origin.y, (val.z ?? 0) - origin.z) <= radius + 2 + this.modelRadius * (val.scale ?? 1)) things.push(val);
          }
        }
      }
      const animTicks = titleScene ? this.presentationTicks : this.ticks;
      const resolvedMap = /* @__PURE__ */ new Map();
      const resolveOne = (thing) => {
        const cached = resolvedMap.get(thing);
        if (cached) return cached;
        const out = resolveAnimatedThing(thing, this.config.animations, animTicks, this.config.tickRate);
        resolvedMap.set(thing, out);
        return out;
      };
      things = things.map(resolveOne);
      const resolvedCamera = camera.backdrop && Array.isArray(camera.backdrop.things) ? { ...camera, backdrop: { ...camera.backdrop, things: camera.backdrop.things.map(resolveOne) } } : camera;
      for (const thing of things) {
        if (!titleScene && this.config.world && thing.sprite && thing.visible !== false) {
          throw new Error("Voxel world entities must use block models rather than billboard sprites");
        }
        if (!thing.model || thing.visible === false) continue;
        if (!this.config.models?.[thing.model]) throw new Error(`Unknown pixel-3d model: ${thing.model}`);
        if (thing.sprite) throw new Error("Pixel-3d things must use either model or sprite, not both");
        if (!Number.isFinite(thing.dissolve ?? 0) || (thing.dissolve ?? 0) < 0 || (thing.dissolve ?? 0) > 1) {
          throw new Error("Pixel-3d model dissolve must be between 0 and 1");
        }
        if (![thing.x, thing.y, thing.z ?? 0, thing.angle ?? 0, thing.pitch ?? 0, thing.scale ?? 1].every(Number.isFinite) || (thing.scale ?? 1) <= 0) throw new Error("Pixel-3d model position/angle must be finite and scale must be positive");
      }
      const tethers = [];
      const tetherPaths = titleScene ? titleScene.tethers : this.config.tethers;
      for (const path of tetherPaths ?? []) {
        const value = path.split(".").reduce((v, k) => v?.[k], state);
        for (const item of Array.isArray(value) ? value : [value]) {
          if (item === null || item === void 0) continue;
          if (tethers.length >= 64) throw new Error("Pixel-3d supports up to 64 tethers per frame");
          tethers.push(validateTether(item));
        }
      }
      let weapon = void 0;
      if (this.config.weapon) {
        weapon = this.config.weapon.split(".").reduce((v, k) => v?.[k], state);
      }
      const flash = Number(state.flash || 0);
      const status = String(state.status || "ready");
      const level = state.level === void 0 ? void 0 : Number(state.level);
      const level_map = state.level_map ? String(state.level_map) : void 0;
      const message = state.message ? String(state.message) : void 0;
      const lights = titleScene ? titleScene.lights : this.config.lights;
      return {
        title_scene: titleScene,
        presentation_time: presentationTime,
        camera: resolvedCamera,
        things,
        tethers,
        lights: lights ? validatePointLights(state[lights]) : [],
        weapon: titleScene ? void 0 : weapon,
        flash: titleScene ? 0 : flash,
        status,
        level,
        level_map,
        message,
        ui: this.paused && this.config.pauseUi && status === "playing" ? validateHud(state[this.config.pauseUi], this.config.sprites) : this.config.ui ? validateHud(state[this.config.ui], this.config.sprites) : void 0,
        paused: this.paused,
        time: this.ticks / this.config.tickRate,
        presentation: this.config.presentation,
        hud_text: this.app.derived.hud_text !== void 0 ? String(this.app.derived.hud_text) : state.hud_text ? String(state.hud_text) : void 0,
        wall_overrides: Array.isArray(state.wall_overrides) ? state.wall_overrides.flatMap((tile) => {
          const texture = Object.keys(this.config.textures).indexOf(tile.texture);
          return texture >= 0 ? [{ x: tile.x, y: tile.y, texture }] : [];
        }) : []
      };
    }
    frameHud(stats) {
      let ui = stats.ui;
      if (ui?.callout) {
        const point = this.raycaster.projectPoint(stats.camera, ui.callout.target);
        const scale = this.raycaster.hudScale;
        ui = { ...ui, callout: {
          ...ui.callout,
          selected: this.calloutFocus % Math.max(1, ui.callout.actions.length),
          screen: point ? { x: point.x / scale, y: point.y / scale } : void 0
        } };
      }
      if (ui?.buttons) ui = { ...ui, buttons: ui.buttons.map((b) => b.icon === "sound" ? { ...b, selected: this.muted } : b) };
      this.keyboard.sync(ui?.keyboard);
      return {
        keyboard: ui?.keyboard ? this.keyboard : void 0,
        titleScene: stats.title_scene,
        presentationTime: stats.presentation_time,
        status: stats.status,
        message: stats.message,
        ui,
        paused: stats.paused,
        presentation: stats.presentation,
        hudText: stats.hud_text
      };
    }
    frame(deferredLighting) {
      this.invalidateFrame();
      const stats = this.renderState();
      const world = this.raycaster.config.world;
      this.raycaster.render(
        stats.camera,
        stats.things,
        stats.weapon,
        stats.flash,
        this.frameHud(stats),
        stats.wall_overrides,
        stats.title_scene ? stats.presentation_time : stats.time,
        world && !stats.camera.terrainPose ? validatedVoxelChunks(world) : void 0,
        stats.tethers,
        stats.lights,
        deferredLighting
      );
      return this.raycaster.buffer;
    }
  };

  // src/pixel3d/touch.ts
  var STYLE = `
.rune-pixel3d-surface{position:relative;touch-action:none;isolation:isolate}
.rune-pixel3d-touch{position:absolute;pointer-events:none;display:none;z-index:5;user-select:none;-webkit-user-select:none;touch-action:none}
@media (pointer:coarse),(hover:none){.rune-pixel3d-touch{display:block}}
.rune-pixel3d-touch.is-touch{display:block}
.rune-pixel3d-touch button{pointer-events:auto;touch-action:none;box-sizing:border-box;color:#fff1ce;background:#142432bb;border:2px solid #f6cc4488;font:bold 11px ui-monospace,monospace;min-height:44px;padding:8px;box-shadow:0 2px 12px #0008;user-select:none;-webkit-user-select:none}
.rune-pixel3d-touch button:focus-visible{outline:3px solid #fff;outline-offset:2px}
.rune-pixel3d-touch [data-touch-play]{display:none}
.rune-pixel3d-touch[data-playing=true] [data-touch-play]{display:block}
.rune-pixel3d-touch .move-stick{position:absolute;left:max(12px,env(safe-area-inset-left));bottom:max(12px,env(safe-area-inset-bottom));width:clamp(72px,24vmin,112px);height:clamp(72px,24vmin,112px);border-radius:50%;padding:0;background:radial-gradient(circle,#28465788,#0d172588);opacity:.85}
.move-stick:before{content:'MOVE';position:absolute;left:0;right:0;top:8px;font-size:9px;letter-spacing:1px;color:#d1dce5}
.move-stick .stick-thumb{position:absolute;left:30%;top:30%;width:40%;height:40%;border-radius:50%;background:#f6cc4499;border:2px solid #fff1b9;pointer-events:none;will-change:transform}
.rune-pixel3d-touch .touch-use{position:absolute;right:max(80px,env(safe-area-inset-right));bottom:max(18px,env(safe-area-inset-bottom));width:48px;height:48px;border-radius:50%;background:#455521bb}
.rune-pixel3d-touch .touch-fire{position:absolute;right:max(12px,env(safe-area-inset-right));bottom:max(12px,env(safe-area-inset-bottom));width:60px;height:60px;border-radius:50%;background:#8b302bbb;border-color:#ffa47c;font-size:12px}
.rune-pixel3d-touch .touch-top{position:absolute;right:max(8px,env(safe-area-inset-right));top:max(44px,env(safe-area-inset-top));display:flex;gap:6px;pointer-events:none}
.rune-pixel3d-touch .touch-top button{border-radius:6px;font-size:10px}
.rune-pixel3d-touch .rotate-hint{display:none;position:absolute;left:50%;bottom:calc(100% + 12px);transform:translateX(-50%);background:#0d1725dd;color:#fff1ce;border:1px solid #f6cc44;padding:10px;text-align:center;font:12px ui-monospace,monospace;max-width:70%}
.rune-pixel3d-expanded-page{overflow:hidden!important}
.rune-pixel3d-expanded{position:fixed!important;inset:0!important;width:100vw!important;height:100dvh!important;max-width:none!important;max-height:none!important;z-index:2147483646!important;margin:0!important;border:0!important}
.rune-pixel3d-surface:fullscreen,.rune-pixel3d-expanded{display:flex;align-items:center;justify-content:center;background:#060709}
.rune-pixel3d-surface:fullscreen canvas,.rune-pixel3d-expanded canvas{width:min(100vw,160dvh)!important;max-width:none!important;height:auto!important;max-height:100dvh!important;touch-action:none}
@media (orientation:portrait){.rune-pixel3d-touch[data-expanded=true] .rotate-hint{display:block}}
`;
  function mountTouch(canvas, surface, bindings) {
    const style = document.createElement("style");
    style.textContent = STYLE;
    document.head.appendChild(style);
    surface.classList.add("rune-pixel3d-surface");
    const overlay2 = document.createElement("div");
    overlay2.className = "rune-pixel3d-touch";
    overlay2.innerHTML = `<button class="move-stick" data-touch-play aria-label="Move joystick"><span class="stick-thumb"></span></button>
    <button class="touch-fire" data-touch-play aria-label="Fire weapon">FIRE</button>
    <button class="touch-use" data-touch-play aria-label="Use terminal or elevator">USE</button>
    <div class="touch-top"><button data-touch-play class="touch-pause" aria-label="Pause game">PAUSE</button><button class="touch-fullscreen" aria-label="Toggle fullscreen">FULL</button></div>
    <span class="rotate-hint">Rotate your device for landscape play</span>`;
    surface.appendChild(overlay2);
    const stick = overlay2.querySelector(".move-stick");
    const thumb = overlay2.querySelector(".stick-thumb");
    const use = overlay2.querySelector(".touch-use");
    const fire = overlay2.querySelector(".touch-fire");
    const full = overlay2.querySelector(".touch-fullscreen");
    const pause = overlay2.querySelector(".touch-pause");
    const abort = new AbortController();
    function listen(target, name2, handler) {
      target.addEventListener(name2, handler, { signal: abort.signal, passive: false });
    }
    let moveId = null, aimId = null, useId = null, fireId = null;
    let aimX = 0, fireX = 0;
    function capture(target, id) {
      try {
        target.setPointerCapture(id);
      } catch {
      }
    }
    function release(target, id) {
      if (id !== null) try {
        target.releasePointerCapture(id);
      } catch {
      }
    }
    function touch(event) {
      return event.pointerType === "touch" || event.pointerType === "pen";
    }
    function activate(event) {
      event.preventDefault();
      event.stopPropagation();
      overlay2.classList.add("is-touch");
      bindings.interact();
      canvas.focus({ preventScroll: true });
    }
    function moveStick(event) {
      const rect = stick.getBoundingClientRect(), radius = rect.width * 0.36;
      let x = (event.clientX - rect.left - rect.width / 2) / radius;
      let y = (event.clientY - rect.top - rect.height / 2) / radius;
      const length = Math.hypot(x, y);
      if (length < 0.15) {
        x = 0;
        y = 0;
      } else {
        const strength = Math.min(1, (length - 0.15) / 0.85);
        x = x / length * strength;
        y = y / length * strength;
      }
      bindings.move(x, -y);
      thumb.style.transform = `translate(${x * radius}px,${y * radius}px)`;
    }
    listen(stick, "pointerdown", (e) => {
      if (moveId !== null || !bindings.playing()) return;
      activate(e);
      moveId = e.pointerId;
      capture(stick, moveId);
      moveStick(e);
    });
    listen(use, "pointerdown", (e) => {
      if (useId !== null || !bindings.playing()) return;
      activate(e);
      useId = e.pointerId;
      capture(use, useId);
      bindings.use(true, true);
    });
    listen(fire, "pointerdown", (e) => {
      if (fireId !== null || !bindings.playing()) return;
      activate(e);
      if (bindings.paused()) {
        bindings.resume();
        return;
      }
      fireId = e.pointerId;
      fireX = e.clientX;
      capture(fire, fireId);
      bindings.fire(true, true);
    });
    listen(surface, "pointerdown", (e) => {
      if (!touch(e) || e.target.closest("button") || aimId !== null) return;
      activate(e);
      if (!bindings.playing()) {
        bindings.advance();
        return;
      }
      if (bindings.paused()) {
        bindings.resume();
        return;
      }
      aimId = e.pointerId;
      aimX = e.clientX;
      capture(surface, aimId);
    });
    listen(document, "pointermove", (e) => {
      if (e.pointerId === moveId) {
        e.preventDefault();
        moveStick(e);
      }
      if (e.pointerId === aimId) {
        e.preventDefault();
        bindings.look((e.clientX - aimX) * 1200 / Math.max(1, canvas.getBoundingClientRect().width));
        aimX = e.clientX;
      }
      if (e.pointerId === fireId) {
        e.preventDefault();
        bindings.look((e.clientX - fireX) * 1200 / Math.max(1, canvas.getBoundingClientRect().width));
        fireX = e.clientX;
      }
    });
    function end(e) {
      if (e.pointerId === moveId) {
        moveId = null;
        bindings.move(0, 0);
        thumb.style.transform = "";
      }
      if (e.pointerId === aimId) aimId = null;
      if (e.pointerId === fireId) {
        fireId = null;
        bindings.fire(false, false, e.type !== "pointerup");
      }
      if (e.pointerId === useId) {
        useId = null;
        bindings.use(false, false, e.type !== "pointerup");
      }
    }
    for (const name2 of ["pointerup", "pointercancel", "lostpointercapture"]) listen(document, name2, end);
    for (const [button, action] of [[full, bindings.fullscreen], [pause, bindings.pause]]) {
      listen(button, "pointerdown", (e) => {
        activate(e);
        action();
      });
      listen(button, "click", (e) => {
        e.preventDefault();
        e.stopPropagation();
      });
    }
    function position() {
      const frame = canvas.getBoundingClientRect(), parent2 = surface.getBoundingClientRect();
      overlay2.style.left = `${frame.left - parent2.left - surface.clientLeft}px`;
      overlay2.style.top = `${frame.top - parent2.top - surface.clientTop}px`;
      overlay2.style.width = `${frame.width}px`;
      overlay2.style.height = `${frame.height}px`;
    }
    const resize = new ResizeObserver(position);
    resize.observe(canvas);
    resize.observe(surface);
    position();
    function reset() {
      const m = moveId, a = aimId, u = useId, f = fireId;
      moveId = aimId = useId = fireId = null;
      release(stick, m);
      release(surface, a);
      release(use, u);
      release(fire, f);
      thumb.style.transform = "";
      bindings.move(0, 0);
      bindings.fire(false);
      bindings.use(false);
    }
    return {
      reset,
      update() {
        overlay2.dataset.playing = String(bindings.playing());
        overlay2.dataset.expanded = String(bindings.expanded());
        const paused = bindings.paused();
        pause.textContent = paused ? "RESUME" : "PAUSE";
        pause.setAttribute("aria-label", paused ? "Resume game" : "Pause game");
        full.textContent = bindings.expanded() ? "EXIT" : "FULL";
      },
      dispose() {
        reset();
        abort.abort();
        resize.disconnect();
        overlay2.remove();
        style.remove();
        surface.classList.remove("rune-pixel3d-surface");
      }
    };
  }

  // src/pixel3d/fullscreen.ts
  function isStandaloneApp() {
    return Boolean(window.matchMedia?.("(display-mode: standalone)").matches || window.matchMedia?.("(display-mode: fullscreen)").matches || window.navigator?.standalone);
  }
  function createFullscreen(surface, changed) {
    const doc = surface.ownerDocument;
    const element = surface;
    const orientation = screen.orientation;
    let fallback = false, locked = false, busy = false, disposed = false, exitRequested = false;
    const expanded = () => fallback || doc.fullscreenElement === surface || doc.webkitFullscreenElement === surface;
    const notifyParent = (value) => {
      if (window.parent !== window) window.parent.postMessage({ type: "toggle_fullscreen", is_fullscreen: value }, "*");
    };
    const unlock = () => {
      if (locked) {
        try {
          orientation?.unlock?.();
        } catch {
        }
        locked = false;
      }
    };
    const fallbackMode = (value) => {
      fallback = value;
      surface.classList.toggle("rune-pixel3d-expanded", value);
      doc.documentElement.classList.toggle("rune-pixel3d-expanded-page", value);
      notifyParent(value);
    };
    const onChange = () => {
      if (!expanded()) unlock();
      changed();
    };
    doc.addEventListener("fullscreenchange", onChange);
    doc.addEventListener("webkitfullscreenchange", onChange);
    async function exit() {
      if (doc.pointerLockElement && surface.contains(doc.pointerLockElement)) doc.exitPointerLock?.();
      if (fallback) fallbackMode(false);
      if (doc.fullscreenElement === surface) await doc.exitFullscreen();
      else if (doc.webkitFullscreenElement === surface) await doc.webkitExitFullscreen?.();
      unlock();
      changed();
    }
    const onEscape = (event) => {
      if (event.code !== "Escape" || event.repeat || !expanded() && !busy) return;
      exitRequested = true;
      event.preventDefault();
      event.stopPropagation();
      void exit().catch(() => {
        unlock();
        changed();
      });
    };
    doc.addEventListener("keydown", onEscape, true);
    return {
      expanded,
      startStandalone() {
        if (disposed || expanded()) return;
        fallbackMode(true);
        changed();
      },
      async toggle() {
        if (busy || disposed) return;
        busy = true;
        exitRequested = false;
        try {
          if (expanded()) {
            await exit();
            return;
          }
          try {
            if (element.requestFullscreen) await element.requestFullscreen({ navigationUI: "hide" });
            else if (element.webkitRequestFullscreen) await element.webkitRequestFullscreen();
            else fallbackMode(true);
          } catch {
            if (!disposed && !exitRequested) fallbackMode(true);
          }
          if (disposed || exitRequested) {
            await exit();
            return;
          }
          try {
            if (orientation?.lock) {
              await orientation.lock("landscape");
              locked = true;
            }
          } catch {
          }
          if (!expanded()) unlock();
          if (disposed) await exit();
          changed();
        } finally {
          busy = false;
        }
      },
      dispose() {
        disposed = true;
        doc.removeEventListener("fullscreenchange", onChange);
        doc.removeEventListener("webkitfullscreenchange", onChange);
        doc.removeEventListener("keydown", onEscape, true);
        void exit().catch(() => {
          unlock();
          fallbackMode(false);
        });
      }
    };
  }

  // src/pixel3d/webgl.ts
  var TAU = 2 * Math.PI;
  var radians = (degrees) => degrees * Math.PI / 180;
  var blend = (from, to, t) => from + (to - from) * t;
  var blendAngle = (from, to, t) => from + (((to - from + 180) % 360 + 360) % 360 - 180) * t;
  var rgb = (value) => [(value & 255) / 255, (value >>> 8 & 255) / 255, (value >>> 16 & 255) / 255];
  var tetherRod = /* @__PURE__ */ Symbol("tether rod");
  var tetherJoint = /* @__PURE__ */ Symbol("tether joint");
  function mesh(model) {
    const data = [];
    for (const { from, size, color, shape } of model.blocks) {
      const [r, g, b] = rgb(color);
      const vertex2 = (p, shade3, normal = [0, 0, 0]) => {
        data.push(
          from[0] + p[0] * size[0],
          from[1] + p[1] * size[1],
          from[2] + p[2] * size[2],
          r,
          g,
          b,
          ...normal,
          shade3
        );
      };
      const quad = (a, b2, c, d, shade3) => {
        for (const p of [a, b2, c, a, c, d]) vertex2(p, shade3);
      };
      if (shape === "sphere") {
        const point = (row, col) => {
          const phi = Math.PI * row / 16, theta = TAU * col / 24;
          return [Math.sin(phi) * Math.cos(theta), Math.sin(phi) * Math.sin(theta), Math.cos(phi)];
        };
        for (let row = 0; row < 16; row++) for (let col = 0; col < 24; col++) {
          const a = point(row, col), b2 = point(row + 1, col);
          const c = point(row + 1, col + 1), d = point(row, col + 1);
          for (const n of [a, b2, c, a, c, d]) vertex2([0.5 + n[0] / 2, 0.5 + n[1] / 2, 0.5 + n[2] / 2], 0, n);
        }
      } else if (shape === "cylinder") {
        for (let col = 0; col < 24; col++) {
          const a = TAU * col / 24, b2 = TAU * (col + 1) / 24;
          const n = [Math.cos(a), Math.sin(a), 0], m = [Math.cos(b2), Math.sin(b2), 0];
          const p = (v, z) => [0.5 + v[0] / 2, 0.5 + v[1] / 2, z];
          const a0 = p(n, 0), a1 = p(n, 1), b0 = p(m, 0), b1 = p(m, 1);
          vertex2(a0, 0, n);
          vertex2(b0, 0, m);
          vertex2(b1, 0, m);
          vertex2(a0, 0, n);
          vertex2(b1, 0, m);
          vertex2(a1, 0, n);
          for (const v of [a0, b0, [0.5, 0.5, 0]]) vertex2(v, 0.55);
          for (const v of [a1, b1, [0.5, 0.5, 1]]) vertex2(v, 0.8875);
        }
      } else {
        const a = [0, 0, 0], b2 = [1, 0, 0], c = [1, 1, 0], d = [0, 1, 0];
        const ramp = shape === "ramp", low = ramp ? 0 : 1;
        const e = [0, 0, low], f = [1, 0, 1], g2 = [1, 1, 1], h = [0, 1, low];
        quad(a, b2, c, d, 1);
        quad(e, f, g2, h, ramp ? 0.9 : 1);
        quad(b2, c, g2, f, 0.8);
        if (!ramp) quad(a, d, h, e, 0.8);
        quad(a, b2, f, e, 0.65);
        quad(d, c, g2, h, 0.65);
      }
    }
    return new Float32Array(data);
  }
  var header = "#version 300 es\nprecision highp float;\nprecision highp int;\n";
  var colorPass = `
uniform vec3 palette[16];
uniform int bands;
uniform float light;
uniform vec3 tint;
vec3 finishColor(vec3 color) {
  color = clamp(color + tint, 0.0, 1.0) * light;
  if (bands == 0) return color;
  float luma = dot(color, vec3(54.0, 183.0, 19.0)) / 256.0;
  return palette[min(bands - 1, int(luma * float(bands)))];
}
`;
  var skyVertex = `
void main() {
  vec2 pos = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  gl_Position = vec4(pos * 2.0 - 1.0, 0, 1);
}
`;
  var skyFragment = `
uniform vec2 viewport, heading, tilt;
uniform float fov, drift, cloudWave, cloudGlow, skyTime;
uniform uint seed;
uniform vec3 horizon, zenith, cloud, below;
out vec4 painted;
float noise(ivec2 xy, uint salt) {
  uint n = uint(xy.x) * 374761393u + uint(xy.y) * 668265263u + salt;
  n = (n ^ (n >> 13u)) * 1274126177u;
  return float(n ^ (n >> 16u)) / 4294967295.0;
}
float density(vec2 p, uint salt, int mask) {
  ivec2 cell = ivec2(floor(p));
  vec2 f = smoothstep(0.0, 1.0, fract(p));
  int x = cell.x & mask, xx = (cell.x + 1) & mask;
  float a = mix(noise(ivec2(x, cell.y), salt), noise(ivec2(xx, cell.y), salt), f.x);
  float b = mix(noise(ivec2(x, cell.y+1), salt), noise(ivec2(xx, cell.y+1), salt), f.x);
  return clamp((mix(a, b, f.y) - 0.5) * 4.0, 0.0, 1.0);
}
void main() {
  vec2 p = gl_FragCoord.xy / viewport - 0.5;
  vec2 right = vec2(-heading.y, heading.x);
  vec2 dir = heading * (tilt.x - tilt.y * p.y) + right * (2.0 * fov * p.x);
  float u = atan(dir.y, dir.x) * (64.0 / 6.28318530718);
  float rz = tilt.y + tilt.x * p.y;
  vec3 color;
  if (rz < 0.0) {
    float depth = min(1.0, -rz);
    color = mix(horizon, below, floor(sqrt(depth) * 32.0) / 32.0);
    float farCloud = density(vec2(u + drift * 0.35, depth * 23.0), seed, 63);
    float nearCloud = density(vec2(u / 2.0 + drift, depth * 14.0 + 13.0), seed + 719u, 31);
    color = mix(color, cloud, (farCloud * 0.18 + nearCloud * 0.42) * min(1.0, depth * 7.0));
  } else {
    float h = min(1.0, rz * 2.0);
    color = mix(horizon, zenith, floor(h * 16.0) / 16.0);
    float wave = cloudWave * sin(atan(dir.y, dir.x) * 3.0 + skyTime * 0.35);
    float d = density(vec2(u + drift, h * 12.0 + wave), seed, 63);
    float fade = min(1.0, h * 5.0);
    color = mix(color, cloud, d * fade);
    color = mix(color, vec3(1.0), cloudGlow * d * d * fade * 0.5);
  }
  painted = vec4(finishColor(color), 1);
}
`;
  var modelVertex = `
layout(location=0) in vec3 point;
layout(location=1) in vec3 color;
layout(location=2) in vec4 shade;
layout(location=3) in vec4 positionScale;
layout(location=4) in vec3 rotationDissolve;
layout(location=5) in vec3 tiltStretch;
layout(location=6) in vec4 instanceColor;
uniform vec3 eye;
uniform vec2 heading, tilt;
uniform float fov;
out vec3 pigment;
out vec4 shading;
flat out float dissolve;
void main() {
  vec3 local = point * positionScale.w;
  local.z *= tiltStretch.z;
  local.xz = vec2(tiltStretch.x * local.x + tiltStretch.y * local.z,
    -tiltStretch.y * local.x + tiltStretch.x * local.z);
  vec2 rotation = rotationDissolve.xy;
  vec3 p = positionScale.xyz - eye + vec3(rotation.x*local.x - rotation.y*local.y,
    rotation.y*local.x + rotation.x*local.y, local.z);
  float forward = dot(p.xy, heading);
  float side = dot(p.xy, vec2(-heading.y, heading.x));
  float distance = forward*tilt.x + p.z*tilt.y;
  float up = p.z*tilt.x - forward*tilt.y;
  // Near 0.05 and far 1000, with perspective division by distance.
  gl_Position = vec4(side/fov, 2.0*up, 1.000100005*distance - 0.100005, distance);
  pigment = mix(color, instanceColor.rgb, instanceColor.a);
  shading = shade;
  dissolve = rotationDissolve.z;
}
`;
  var modelFragment = `
in vec3 pigment;
in vec4 shading;
flat in float dissolve;
uniform float height;
out vec4 painted;
void main() {
  if (dissolve > 0.0) {
    uvec2 p = uvec2(gl_FragCoord.x, height - gl_FragCoord.y) / 2u;
    uint hash = p.x * 73856093u ^ p.y * 19349663u;
    if (float((hash ^ (hash >> 13u)) * 1274126177u) / 4294967296.0 < dissolve) discard;
  }
  float shade = shading.w;
  if (shade == 0.0) shade = 0.55 + 0.45 * max(0.0, dot(normalize(shading.xyz), vec3(-0.4,-0.5,0.75)));
  painted = vec4(finishColor(floor(pigment * shade * 255.0) / 255.0), 1);
}
`;
  var silhouetteFragment = `
uniform highp sampler2D sceneColor, sceneDepth;
uniform int radius, diagonal;
uniform vec3 ink;
out vec4 painted;
float distanceAt(ivec2 pixel) {
  ivec2 limit = textureSize(sceneDepth, 0) - 1;
  float depth = texelFetch(sceneDepth, clamp(pixel, ivec2(0), limit), 0).r;
  return 50.0 / (1000.0 - 999.95 * depth);
}
void main() {
  ivec2 p = ivec2(gl_FragCoord.xy);
  ivec2 x = ivec2(radius, 0), y = ivec2(0, radius);
  float edge = min(min(distanceAt(p-x), distanceAt(p+x)), min(distanceAt(p-y), distanceAt(p+y)));
  if (diagonal > 0) {
    ivec2 a = ivec2(diagonal, diagonal), b = ivec2(diagonal, -diagonal);
    edge = min(edge, min(min(distanceAt(p-a), distanceAt(p+a)), min(distanceAt(p-b), distanceAt(p+b))));
  }
  if (distanceAt(p) - edge > max(0.12, edge * 0.025)) painted = vec4(ink, 1);
  else painted = texelFetch(sceneColor, p, 0);
}
`;
  function createWebGlRenderer(canvas, models = {}) {
    const context = canvas.getContext("webgl2", { alpha: false, antialias: false, depth: true, failIfMajorPerformanceCaveat: true });
    if (!context) return void 0;
    const gl = context;
    gl.disable(gl.DITHER);
    const programs = [];
    const shaders = [];
    const batches = /* @__PURE__ */ new Map();
    const skyVao = gl.createVertexArray();
    let target;
    const clearTarget = () => {
      if (!target) return;
      gl.deleteFramebuffer(target.framebuffer);
      gl.deleteTexture(target.color);
      gl.deleteTexture(target.depth);
      target = void 0;
    };
    const dispose = () => {
      clearTarget();
      gl.deleteVertexArray(skyVao);
      for (const { vao, mesh: mesh2, instances } of batches.values()) {
        gl.deleteVertexArray(vao);
        gl.deleteBuffer(mesh2);
        gl.deleteBuffer(instances);
      }
      for (const p of programs) gl.deleteProgram(p);
      for (const s of shaders) gl.deleteShader(s);
    };
    const program = (vertex2, fragment, names) => {
      const handle = gl.createProgram();
      if (!handle) throw new Error("Could not allocate a WebGL program");
      programs.push(handle);
      for (const [type, source] of [[gl.VERTEX_SHADER, header + vertex2], [gl.FRAGMENT_SHADER, header + colorPass + fragment]]) {
        const shader = gl.createShader(type);
        if (!shader) throw new Error("Could not allocate a WebGL shader");
        shaders.push(shader);
        gl.shaderSource(shader, source);
        gl.compileShader(shader);
        if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? "Shader compile failed");
        gl.attachShader(handle, shader);
      }
      gl.linkProgram(handle);
      if (!gl.getProgramParameter(handle, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(handle) ?? "Program link failed");
      const loc = Object.fromEntries([...names, "bands", "palette[0]", "light", "tint"].map((name2) => [name2, gl.getUniformLocation(handle, name2)]));
      return { handle, loc };
    };
    try {
      let bindSilhouetteTarget2 = function() {
        const { width, height } = canvas;
        if (target?.width === width && target.height === height) {
          gl.bindFramebuffer(gl.FRAMEBUFFER, target.framebuffer);
          return target;
        }
        clearTarget();
        const framebuffer = gl.createFramebuffer(), color = gl.createTexture(), depth = gl.createTexture();
        if (!framebuffer || !color || !depth) {
          gl.deleteFramebuffer(framebuffer);
          gl.deleteTexture(color);
          gl.deleteTexture(depth);
          throw new Error("Could not allocate a WebGL silhouette target");
        }
        target = { framebuffer, color, depth, width, height };
        gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer);
        for (const [texture, format, attachment] of [
          [color, gl.RGBA8, gl.COLOR_ATTACHMENT0],
          [depth, gl.DEPTH_COMPONENT24, gl.DEPTH_ATTACHMENT]
        ]) {
          gl.bindTexture(gl.TEXTURE_2D, texture);
          gl.texStorage2D(gl.TEXTURE_2D, 1, format, width, height);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
          gl.framebufferTexture2D(gl.FRAMEBUFFER, attachment, gl.TEXTURE_2D, texture, 0);
        }
        if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) {
          throw new Error("WebGL silhouette target is incomplete");
        }
        return target;
      }, batchFor2 = function(name2) {
        const cached = batches.get(name2);
        if (cached) return cached;
        const vertices = mesh(typeof name2 === "symbol" ? tetherModel(name2 === tetherJoint) : models[name2]);
        const buffer = gl.createBuffer(), instances = gl.createBuffer(), vao = gl.createVertexArray();
        if (!buffer || !instances || !vao) {
          gl.deleteBuffer(buffer);
          gl.deleteBuffer(instances);
          gl.deleteVertexArray(vao);
          throw new Error("Could not allocate a WebGL mesh");
        }
        const batch = {
          vao,
          mesh: buffer,
          instances,
          vertices: vertices.length / 10,
          transforms: new Float32Array(floatsPerInstance * 8),
          count: 0,
          capacity: 0
        };
        batches.set(name2, batch);
        gl.bindVertexArray(vao);
        gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
        gl.bufferData(gl.ARRAY_BUFFER, vertices, gl.STATIC_DRAW);
        [3, 3, 4].forEach((count, index2) => {
          gl.enableVertexAttribArray(index2);
          gl.vertexAttribPointer(index2, count, gl.FLOAT, false, 40, index2 * 12);
        });
        gl.bindBuffer(gl.ARRAY_BUFFER, instances);
        for (const [location2, count, offset] of [[3, 4, 0], [4, 3, 16], [5, 3, 28], [6, 4, 40]]) {
          gl.enableVertexAttribArray(location2);
          gl.vertexAttribPointer(location2, count, gl.FLOAT, false, floatsPerInstance * 4, offset);
          gl.vertexAttribDivisor(location2, 1);
        }
        return batch;
      }, queue2 = function(batch, instance, overrideColor) {
        const offset = batch.count++ * floatsPerInstance;
        if (offset === batch.transforms.length) {
          const resized = new Float32Array(batch.transforms.length * 2);
          resized.set(batch.transforms);
          batch.transforms = resized;
        }
        const data = batch.transforms, rotation = radians(instance.angle ?? 0);
        const tilt = instance.axisTilt ?? radians(instance.pitch ?? 0);
        data[offset] = instance.x;
        data[offset + 1] = instance.y;
        data[offset + 2] = instance.z ?? 0;
        data[offset + 3] = instance.scale ?? 1;
        data[offset + 4] = Math.cos(rotation);
        data[offset + 5] = Math.sin(rotation);
        data[offset + 6] = instance.dissolve ?? 0;
        data[offset + 7] = Math.cos(tilt);
        data[offset + 8] = Math.sin(tilt);
        data[offset + 9] = instance.axialScale ?? 1;
        data[offset + 10] = overrideColor?.[0] ?? 0;
        data[offset + 11] = overrideColor?.[1] ?? 0;
        data[offset + 12] = overrideColor?.[2] ?? 0;
        data[offset + 13] = overrideColor ? 1 : 0;
      };
      var bindSilhouetteTarget = bindSilhouetteTarget2, batchFor = batchFor2, queue = queue2;
      const skyProgram = program(skyVertex, skyFragment, ["viewport", "heading", "tilt", "fov", "drift", "cloudWave", "cloudGlow", "skyTime", "seed", "horizon", "zenith", "cloud", "below"]);
      const modelProgram = program(modelVertex, modelFragment, ["eye", "heading", "tilt", "fov", "height"]);
      let silhouetteProgram;
      const floatsPerInstance = 14;
      let palette = [];
      const setPalette = (colors) => {
        palette = colors?.flatMap((c) => [(c >>> 16) / 255, (c >>> 8 & 255) / 255, (c & 255) / 255]) ?? [];
      };
      let captured, previous;
      const capture = (frame, sky, fov, interpolate2) => {
        const time = frame.title_scene ? frame.presentation_time : frame.time;
        const old = captured;
        previous = interpolate2 && old?.poses && old.sky === sky && old.frame.status === frame.status && old.frame.level === frame.level && time > old.time && time - old.time < 0.1 ? old : void 0;
        const poses = interpolate2 ? /* @__PURE__ */ new Map() : void 0;
        if (poses) for (const thing of frame.things) {
          if (thing.visible !== false && thing.model) {
            const { x, y, z, angle, pitch, scale, model } = thing;
            poses.set(thing, { x, y, z, angle, pitch, scale, model });
          }
        }
        const tethers = interpolate2 && frame.tethers.length ? /* @__PURE__ */ new Map() : void 0;
        if (tethers) for (const tether of frame.tethers) {
          if (tether.visible !== false) tethers.set(tether, { ...tether, points: tether.points.map((p) => [...p]) });
        }
        captured = { frame, camera: { ...frame.camera }, sky, fov, time, poses, tethers };
      };
      const resetInterpolation = () => {
        captured = previous = void 0;
      };
      const draw = (alpha = 1, outlineRadius = 0) => {
        if (gl.isContextLost()) throw new Error("WebGL context lost");
        if (!captured) throw new Error("WebGL frame has not been prepared");
        const { frame, sky, fov: fovDegrees } = captured;
        const { things } = frame;
        const target2 = captured.camera;
        const oldCamera = previous?.camera;
        const t = Math.max(0, Math.min(1, alpha));
        const camera = oldCamera && t < 1 && Math.hypot(target2.x - oldCamera.x, target2.y - oldCamera.y, (target2.height ?? 0.5) - (oldCamera.height ?? 0.5)) < 4 ? {
          x: blend(oldCamera.x, target2.x, t),
          y: blend(oldCamera.y, target2.y, t),
          height: blend(oldCamera.height ?? 0.5, target2.height ?? 0.5, t),
          angle: blendAngle(oldCamera.angle, target2.angle, t),
          pitch: blend(oldCamera.pitch ?? 0, target2.pitch ?? 0, t)
        } : target2;
        const yaw = radians(camera.angle), pitch = radians(camera.pitch ?? 0);
        const heading = [Math.cos(yaw), Math.sin(yaw)];
        const tilt = [Math.cos(pitch), Math.sin(pitch)];
        const fov = Math.tan(radians(fovDegrees) / 2);
        const light = Math.max(0, 1 - (frame.ui?.cinema?.fade ?? 0));
        const flash = Math.min(1, frame.flash * 0.12);
        const red = Math.floor(180 * flash) / 255, other = -Math.floor(50 * flash) / 255;
        const time = previous ? blend(previous.time, captured.time, t) : captured.time;
        const setup = ({ handle, loc }) => {
          gl.useProgram(handle);
          gl.uniform2f(loc.heading, ...heading);
          gl.uniform2f(loc.tilt, ...tilt);
          gl.uniform1f(loc.fov, fov);
          gl.uniform1f(loc.light, light);
          gl.uniform3f(loc.tint, red, other, other);
          gl.uniform1i(loc.bands, palette.length / 3);
          if (palette.length) gl.uniform3fv(loc["palette[0]"], palette);
          return loc;
        };
        const outlineTarget = outlineRadius ? bindSilhouetteTarget2() : void 0;
        gl.viewport(0, 0, canvas.width, canvas.height);
        gl.disable(gl.DEPTH_TEST);
        const s = setup(skyProgram);
        gl.uniform2f(s.viewport, canvas.width, canvas.height);
        gl.uniform1f(s.drift, time * sky.speed);
        gl.uniform1f(s.cloudWave, sky.cloud_wave ?? 0);
        gl.uniform1f(s.cloudGlow, sky.cloud_glow ?? 0);
        gl.uniform1f(s.skyTime, time);
        gl.uniform1ui(s.seed, sky.seed);
        gl.uniform3f(s.horizon, ...rgb(sky.horizon));
        gl.uniform3f(s.zenith, ...rgb(sky.zenith));
        gl.uniform3f(s.cloud, ...rgb(sky.cloud));
        gl.uniform3f(s.below, ...rgb(sky.below ?? sky.horizon));
        gl.bindVertexArray(skyVao);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
        gl.enable(gl.DEPTH_TEST);
        gl.clear(gl.DEPTH_BUFFER_BIT);
        const m = setup(modelProgram);
        gl.uniform3f(m.eye, camera.x, camera.y, camera.height ?? 0.5);
        gl.uniform1f(m.height, canvas.height);
        for (const batch of batches.values()) batch.count = 0;
        for (const thing of things) {
          if (!thing.model || thing.visible === false || thing.dissolve === 1) continue;
          let { x, y, z = 0, angle = 0, pitch: pitch2 = 0, scale = 1 } = thing;
          const old = t < 1 ? previous?.poses?.get(thing) : void 0;
          if (old && old.model === thing.model && Math.hypot(x - old.x, y - old.y, z - (old.z ?? 0)) < 4) {
            x = blend(old.x, x, t);
            y = blend(old.y, y, t);
            z = blend(old.z ?? 0, z, t);
            angle = blendAngle(old.angle ?? 0, angle, t);
            pitch2 = blendAngle(old.pitch ?? 0, pitch2, t);
            scale = blend(old.scale ?? 1, scale, t);
          }
          queue2(batchFor2(thing.model), { x, y, z, angle, pitch: pitch2, scale, dissolve: thing.dissolve });
        }
        for (const tether of frame.tethers) {
          if (tether.visible === false) continue;
          const old = t < 1 ? previous?.tethers?.get(tether) : void 0;
          const smooth = old && old.points.length === tether.points.length && tether.points.every((p, i) => Math.hypot(p[0] - old.points[i][0], p[1] - old.points[i][1], p[2] - old.points[i][2]) < 4);
          const pose = smooth ? {
            ...tether,
            slack: blend(old.slack ?? 0, tether.slack ?? 0, t),
            points: tether.points.map((p, i) => [
              blend(old.points[i][0], p[0], t),
              blend(old.points[i][1], p[1], t),
              blend(old.points[i][2], p[2], t)
            ])
          } : tether;
          const color = [(tether.color >>> 16) / 255, (tether.color >>> 8 & 255) / 255, (tether.color & 255) / 255];
          for (const piece of tetherPieces(pose)) queue2(batchFor2(piece.joint ? tetherJoint : tetherRod), piece, color);
        }
        for (const batch of batches.values()) {
          if (!batch.count) continue;
          gl.bindVertexArray(batch.vao);
          gl.bindBuffer(gl.ARRAY_BUFFER, batch.instances);
          if (batch.capacity !== batch.transforms.byteLength) {
            batch.capacity = batch.transforms.byteLength;
            gl.bufferData(gl.ARRAY_BUFFER, batch.capacity, gl.DYNAMIC_DRAW);
          }
          gl.bufferSubData(gl.ARRAY_BUFFER, 0, batch.transforms, 0, batch.count * floatsPerInstance);
          gl.drawArraysInstanced(gl.TRIANGLES, 0, batch.vertices, batch.count);
        }
        if (outlineTarget) {
          silhouetteProgram ?? (silhouetteProgram = program(skyVertex, silhouetteFragment, ["sceneColor", "sceneDepth", "radius", "diagonal", "ink"]));
          const { handle, loc } = silhouetteProgram;
          gl.bindFramebuffer(gl.FRAMEBUFFER, null);
          gl.disable(gl.DEPTH_TEST);
          gl.useProgram(handle);
          gl.activeTexture(gl.TEXTURE0);
          gl.bindTexture(gl.TEXTURE_2D, outlineTarget.color);
          gl.uniform1i(loc.sceneColor, 0);
          gl.activeTexture(gl.TEXTURE1);
          gl.bindTexture(gl.TEXTURE_2D, outlineTarget.depth);
          gl.uniform1i(loc.sceneDepth, 1);
          gl.uniform1i(loc.radius, outlineRadius);
          gl.uniform1i(loc.diagonal, Math.floor(outlineRadius / Math.SQRT2));
          gl.uniform3f(loc.ink, palette[0] ?? 0.02, palette[1] ?? 0.01, palette[2] ?? 0.05);
          gl.bindVertexArray(skyVao);
          gl.drawArrays(gl.TRIANGLES, 0, 3);
        }
      };
      return { capture, draw, resetInterpolation, setPalette, dispose };
    } catch (error) {
      dispose();
      throw error;
    }
  }

  // src/pixel3d/gpu_lighting.ts
  var vertex = `#version 300 es
void main() {
  vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));
  gl_Position=vec4(p*2.0-1.0,0,1);
}`;
  var header2 = `#version 300 es
precision highp float;
precision highp int;
out vec4 painted;
`;
  var blur2 = `${header2}
uniform sampler2D source;
uniform ivec2 direction;
vec3 sampleAt(ivec2 p) {
  ivec2 size=textureSize(source,0);
  if(any(lessThan(p,ivec2(0))) || any(greaterThanEqual(p,size))) return vec3(0);
  return floor(texelFetch(source,p,0).rgb*255.0+0.5);
}
void main() {
  ivec2 p=ivec2(gl_FragCoord.xy);
  vec3 sum=sampleAt(p-direction*2)+sampleAt(p-direction)*2.0+
    sampleAt(p)*4.0+sampleAt(p+direction)*2.0+sampleAt(p+direction*2);
  painted=vec4(floor(sum/10.0)/255.0,1);
}`;
  var compose = `${header2}
uniform sampler2D scene, depths, glow, panes, sceneOverlay, hud, palette;
uniform vec2 viewport, heading, tilt;
uniform vec3 eye;
uniform float fov, rowOrigin, haze, flash, fade;
uniform vec3 horizon, outlineColor;
uniform int lightCount, shadowCount, outlineRadius, paletteEnabled, bloomEnabled;
uniform vec4 lightPose[8], lightColor[8], shadowPose[32], shadowSize[32];
vec3 rgbAt(sampler2D image,ivec2 p) {
  return floor(texelFetch(image,p,0).rgb*255.0+0.5);
}
float depthAt(ivec2 p) {
  p=clamp(p,ivec2(0),ivec2(viewport)-1);
  float d=texelFetch(depths,p,0).r;
  return d==0.0 ? 1e30 : d;
}
vec3 glowAt(ivec2 p) {
  return rgbAt(glow,clamp(p,ivec2(0),textureSize(glow,0)-1));
}
vec3 mixGlow(vec3 a,vec3 b,float weight) {
  return floor((a*(4.0-weight)+b*weight)/4.0);
}
void main() {
  ivec2 p=ivec2(int(gl_FragCoord.x),int(viewport.y)-1-int(gl_FragCoord.y));
  float d=depthAt(p), up=(rowOrigin-float(p.y)-0.5)/viewport.y;
  float side=(float(p.x)*2.0/viewport.x-1.0)*fov;
  vec3 color=rgbAt(scene,p);
  for(int i=0;i<8;i++) {
    if(i>=lightCount) break;
    vec4 pose=lightPose[i];
    if(d<pose.z-pose.w || d>pose.z+pose.w) continue;
    vec3 delta=vec3(d*side-pose.x,d*up-pose.y,d-pose.z);
    float edge=1.0-dot(delta,delta)/(pose.w*pose.w);
    if(edge>0.0) color=floor(min(vec3(255),color+lightColor[i].rgb*edge*edge));
  }
  for(int i=0;i<32;i++) {
    if(i>=shadowCount) break;
    vec4 pose=shadowPose[i], size=shadowSize[i];
    float distance=(pose.z-eye.z)/(tilt.y+tilt.x*up);
    if(distance<=0.10) continue;
    if(size.z>0.0 ? d<distance-0.02 : abs(d-distance)>0.055) continue;
    float forward=tilt.x-tilt.y*up;
    vec2 offset=(eye.xy-pose.xy+distance*(heading*forward+vec2(-heading.y,heading.x)*side))/size.xy;
    float strength=(1.0-dot(offset,offset))*pose.w;
    if(strength>0.0) color=floor(color+(vec3(11,9,16)-color)*strength);
  }
  ivec2 tile=p/4;
  vec2 pane=texelFetch(panes,tile,0).rg;
  if(haze>0.0 && d>22.0 && d<1e29)
    color=floor(color+(horizon-color)*haze*min(0.30,(d-22.0)*0.008));
  if(d>pane.x+0.00001 && pane.y>0.0)
    color=floor(color+(vec3(129,201,240)-color)*(pane.y/255.0));
  if(bloomEnabled>0) {
    float wx=float(p.x%4), wy=float(p.y%4);
    vec3 a=mixGlow(glowAt(tile),glowAt(tile+ivec2(0,1)),wy);
    vec3 b=mixGlow(glowAt(tile+ivec2(1,0)),glowAt(tile+ivec2(1,1)),wy);
    color=min(vec3(255),color+mixGlow(a,b,wx));
  }
  if(outlineRadius>0) {
    ivec2 x=ivec2(outlineRadius,0), y=ivec2(0,outlineRadius);
    float near=min(min(depthAt(p-x),depthAt(p+x)),min(depthAt(p-y),depthAt(p+y)));
    int diagonal=int(float(outlineRadius)/sqrt(2.0));
    if(diagonal>0) {
      ivec2 a=ivec2(diagonal,diagonal),b=ivec2(diagonal,-diagonal);
      near=min(near,min(min(depthAt(p-a),depthAt(p+a)),min(depthAt(p-b),depthAt(p+b))));
    }
    if(d-near>max(0.12,near*0.025)) color=outlineColor;
  }
  vec4 overlay=texelFetch(sceneOverlay,p,0);
  if(overlay.a>0.0) color=floor(overlay.rgb*255.0+0.5);
  if(flash>0.0) {
    float amount=min(1.0,flash*0.12);
    color=clamp(color+vec3(floor(180.0*amount),-floor(50.0*amount),-floor(50.0*amount)),0.0,255.0);
  }
  color=floor(color*(1.0-min(1.0,fade)));
  overlay=texelFetch(hud,p,0);
  if(overlay.a>0.0) color=floor(overlay.rgb*255.0+0.5);
  if(paletteEnabled>0) {
    int luma=int(dot(color,vec3(54,183,19))/256.0);
    color=rgbAt(palette,ivec2(luma,0));
  }
  painted=vec4(color/255.0,1);
}`;
  function createGpuLighting(canvas) {
    const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, depth: false, failIfMajorPerformanceCaveat: true });
    if (!gl) return void 0;
    const programs = [], shaders = [];
    const textures = [], framebuffers = [];
    const vao = gl.createVertexArray();
    let disposed = false;
    const dispose = () => {
      if (disposed) return;
      disposed = true;
      gl.deleteVertexArray(vao);
      textures.forEach((t) => gl.deleteTexture(t));
      framebuffers.forEach((f) => gl.deleteFramebuffer(f));
      programs.forEach((p) => gl.deleteProgram(p));
      shaders.forEach((s) => gl.deleteShader(s));
    };
    const program = (fragment, names) => {
      const handle = gl.createProgram();
      if (!handle) throw new Error("GPU lighting program allocation failed");
      programs.push(handle);
      for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
        const shader = gl.createShader(type);
        if (!shader) throw new Error("GPU lighting shader allocation failed");
        shaders.push(shader);
        gl.shaderSource(shader, source);
        gl.compileShader(shader);
        if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? "GPU lighting shader failed");
        gl.attachShader(handle, shader);
      }
      gl.linkProgram(handle);
      if (!gl.getProgramParameter(handle, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(handle) ?? "GPU lighting link failed");
      return { handle, loc: Object.fromEntries(names.map((name2) => [name2, gl.getUniformLocation(handle, name2)])) };
    };
    const texture = () => {
      const t = gl.createTexture();
      if (!t) throw new Error("GPU lighting texture allocation failed");
      textures.push(t);
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      return t;
    };
    try {
      if (!vao) throw new Error("GPU lighting vertex array allocation failed");
      gl.disable(gl.DITHER);
      gl.disable(gl.BLEND);
      gl.disable(gl.DEPTH_TEST);
      gl.bindVertexArray(vao);
      const blurProgram = program(blur2, ["source", "direction"]);
      const finalProgram = program(compose, [
        "scene",
        "depths",
        "glow",
        "panes",
        "sceneOverlay",
        "hud",
        "palette",
        "viewport",
        "heading",
        "tilt",
        "eye",
        "fov",
        "rowOrigin",
        "haze",
        "flash",
        "fade",
        "horizon",
        "outlineColor",
        "lightCount",
        "shadowCount",
        "outlineRadius",
        "paletteEnabled",
        "bloomEnabled",
        "lightPose[0]",
        "lightColor[0]",
        "shadowPose[0]",
        "shadowSize[0]"
      ]);
      const scene = texture(), depths = texture(), emission = texture(), pane = texture(), overlay2 = texture(), hud = texture(), palette = texture(), horizontal = texture(), vertical = texture();
      const targets = [horizontal, vertical].map((t) => {
        const framebuffer = gl.createFramebuffer();
        if (!framebuffer) throw new Error("GPU bloom framebuffer allocation failed");
        framebuffers.push(framebuffer);
        gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0);
        return framebuffer;
      });
      const sizes = /* @__PURE__ */ new Map();
      const upload = (t, w, h, internal, format, type, data) => {
        gl.bindTexture(gl.TEXTURE_2D, t);
        const key2 = `${w}:${h}:${internal}`;
        if (sizes.get(t) !== key2) {
          gl.texImage2D(gl.TEXTURE_2D, 0, internal, w, h, 0, format, type, data);
          sizes.set(t, key2);
        } else if (data) gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, format, type, data);
      };
      let depthData = new Float32Array(0), paneData = new Float32Array(0), emissionData = new Uint32Array(0);
      const lightPose = new Float32Array(32), lightColor = new Float32Array(32), shadowPose = new Float32Array(128), shadowSize = new Float32Array(128);
      const bytes = (data) => new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
      const packedRgb = (color) => [color & 255, color >>> 8 & 255, color >>> 16 & 255];
      const draw = (frame) => {
        if (disposed || gl.isContextLost()) throw new Error("GPU lighting context unavailable");
        gl.disable(gl.DITHER);
        gl.disable(gl.BLEND);
        gl.disable(gl.DEPTH_TEST);
        const { width: w, height: h, enhancement: e } = frame;
        if ((e?.shadows.length ?? 0) > 32) throw new Error("GPU lighting supports up to 32 contact shadows; using CPU");
        const tw = e?.tileWidth ?? Math.ceil(w / 4), th = e?.tileHeight ?? Math.ceil(h / 4);
        if (depthData.length !== w * h) depthData = new Float32Array(w * h);
        if (paneData.length !== tw * th * 2) {
          paneData = new Float32Array(tw * th * 2);
          emissionData = new Uint32Array(tw * th);
        }
        for (let i = 0; i < depthData.length; i++) depthData[i] = Number.isFinite(frame.depth[i]) ? frame.depth[i] : 0;
        let bloomEnabled = false;
        for (let i = 0; i < emissionData.length; i++) {
          paneData[i * 2] = Number.isFinite(e?.paneDepth[i]) ? e.paneDepth[i] : 1e30;
          paneData[i * 2 + 1] = e?.paneAlpha[i] ?? 0;
          emissionData[i] = (4278190080 | (e?.emission.colors[i] ?? 0)) >>> 0;
          if (e?.emission.colors[i]) bloomEnabled = true;
        }
        gl.activeTexture(gl.TEXTURE0);
        upload(scene, w, h, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, bytes(frame.color));
        upload(depths, w, h, gl.R32F, gl.RED, gl.FLOAT, depthData);
        upload(overlay2, w, h, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, bytes(frame.sceneOverlay));
        upload(hud, w, h, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, bytes(frame.hud));
        upload(pane, tw, th, gl.RG32F, gl.RG, gl.FLOAT, paneData);
        upload(emission, tw, th, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, bytes(emissionData));
        if (frame.palette) upload(palette, 256, 1, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, bytes(frame.palette));
        else upload(palette, 1, 1, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
        upload(horizontal, tw, th, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, null);
        upload(vertical, tw, th, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, null);
        gl.bindVertexArray(vao);
        gl.useProgram(blurProgram.handle);
        gl.viewport(0, 0, tw, th);
        gl.uniform1i(blurProgram.loc.source, 0);
        for (let i = 0; i < (bloomEnabled ? 2 : 0); i++) {
          gl.bindFramebuffer(gl.FRAMEBUFFER, targets[i]);
          if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) throw new Error("GPU bloom target incomplete");
          gl.bindTexture(gl.TEXTURE_2D, i ? horizontal : emission);
          gl.uniform2i(blurProgram.loc.direction, i ? 0 : 1, i ? 1 : 0);
          gl.drawArrays(gl.TRIANGLES, 0, 3);
        }
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        gl.viewport(0, 0, w, h);
        gl.useProgram(finalProgram.handle);
        const l = finalProgram.loc;
        for (const [unit, name2, t] of [
          [0, "scene", scene],
          [1, "depths", depths],
          [2, "glow", bloomEnabled ? vertical : emission],
          [3, "panes", pane],
          [4, "sceneOverlay", overlay2],
          [5, "hud", hud],
          [6, "palette", palette]
        ]) {
          gl.activeTexture(gl.TEXTURE0 + unit);
          gl.bindTexture(gl.TEXTURE_2D, t);
          gl.uniform1i(l[name2], unit);
        }
        const pitch = (frame.camera.pitch ?? 0) * Math.PI / 180, cp = Math.cos(pitch), sp = Math.sin(pitch);
        const eye = frame.camera.height ?? 0.5;
        frame.lights.forEach((light, i) => {
          const dx = light.x - frame.camera.x, dy = light.y - frame.camera.y, dz = light.z - eye;
          const forward = dx * frame.dirX + dy * frame.dirY;
          lightPose.set([-dx * frame.dirY + dy * frame.dirX, dz * cp - forward * sp, forward * cp + dz * sp, light.radius], i * 4);
          lightColor.set([
            (light.color >>> 16) * light.intensity,
            (light.color >>> 8 & 255) * light.intensity,
            (light.color & 255) * light.intensity,
            0
          ], i * 4);
        });
        e?.shadows.forEach((s, i) => {
          shadowPose.set([s.x, s.y, s.z, s.strength], i * 4);
          shadowSize.set([s.halfA, s.halfB, s.onGlass ? 1 : 0, 0], i * 4);
        });
        gl.uniform4fv(l["lightPose[0]"], lightPose);
        gl.uniform4fv(l["lightColor[0]"], lightColor);
        gl.uniform4fv(l["shadowPose[0]"], shadowPose);
        gl.uniform4fv(l["shadowSize[0]"], shadowSize);
        gl.uniform1i(l.lightCount, frame.lights.length);
        gl.uniform1i(l.shadowCount, e?.shadows.length ?? 0);
        gl.uniform2f(l.viewport, w, h);
        gl.uniform2f(l.heading, frame.dirX, frame.dirY);
        gl.uniform2f(l.tilt, cp, sp);
        gl.uniform3f(l.eye, frame.camera.x, frame.camera.y, eye);
        gl.uniform1f(l.fov, frame.fov);
        gl.uniform1f(l.rowOrigin, frame.rowOrigin);
        gl.uniform1f(l.haze, e?.haze ?? 0);
        gl.uniform3f(l.horizon, ...packedRgb(e?.horizon ?? 0));
        gl.uniform1f(l.flash, frame.flash);
        gl.uniform1f(l.fade, frame.fade);
        gl.uniform1i(l.outlineRadius, frame.outlineRadius);
        gl.uniform3f(l.outlineColor, ...packedRgb(frame.outlineColor));
        gl.uniform1i(l.paletteEnabled, frame.palette ? 1 : 0);
        gl.uniform1i(l.bloomEnabled, bloomEnabled ? 1 : 0);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
        const error = gl.getError();
        if (error !== gl.NO_ERROR) throw new Error(`GPU lighting failed (WebGL ${error})`);
      };
      return { draw, dispose };
    } catch (error) {
      dispose();
      throw error;
    }
  }

  // src/pixel3d/session.ts
  function connectSession(start) {
    if (window === parent) return;
    function connect(event) {
      if (event.source !== parent || event.data?.type !== "pixel3d-session" || !event.ports[0]) return;
      window.removeEventListener("message", connect);
      const port = event.ports[0];
      const { action, args, sideMaps, keys: keys2 } = event.data.request;
      const send = (event2, detail = "") => port.postMessage({ event: event2, detail });
      const focus = () => document.querySelector("canvas[data-rune-pixel-3d],canvas[data-rune-pixel]")?.focus();
      try {
        const game = start(sideMaps ?? {});
        if (!game.hasAction(action)) throw new Error("Missing game action " + action);
        game.invoke(action, args ?? []);
        game.paused = false;
        focus();
        window.addEventListener("keydown", (e) => {
          if (!keys2?.includes(e.code)) return;
          e.preventDefault();
          e.stopImmediatePropagation();
          if (!e.repeat) send("key", e.code);
        }, true);
        let paused = game.paused;
        port.onmessage = ({ data }) => {
          if (data === "pause" || data === "resume") {
            focus();
            game.paused = data === "pause";
          }
        };
        const monitor = () => {
          if (game.paused !== paused) {
            paused = game.paused;
            send(paused ? "paused" : "running");
          }
          requestAnimationFrame(monitor);
        };
        monitor();
        send("ready");
      } catch (error) {
        send("error", String(error));
      }
    }
    window.addEventListener("message", connect);
  }

  // src/pixel3d/tv.ts
  function stateValue(state, path) {
    return path.split(".").reduce((value, key2) => value !== null && typeof value === "object" ? Reflect.get(value, key2) : void 0, state);
  }
  function createTvNavigation(game) {
    const profile = game.config.tv ?? { wrap: true, summary: [], modes: [] };
    let focused = profile.initial_focus ?? "";
    let active2;
    let volume = profile.master_volume ?? profile.audio_gain ?? 1;
    let selected = 0;
    const size = () => ({ width: game.raycaster.width, height: game.raycaster.height });
    const modal = () => {
      const ui = game.keyboardHud();
      return Boolean(ui?.keyboard || ui?.callout || ui?.grid?.layout === "sidebar");
    };
    function array(path) {
      const value = stateValue(game.app.state, path);
      if (!Array.isArray(value)) throw new Error(`TV state ${path} must be an array`);
      return value;
    }
    const count = (mode) => mode.groups.reduce((total, path) => total + array(path).length, 0);
    function buttons() {
      const { width, height } = size(), ui = game.keyboardHud();
      const hits = collectHudHitRegions(width, height, ui, String(game.app.state.status ?? "playing"), game.paused);
      const entries = (ui?.buttons ?? []).flatMap((button, index2) => {
        const region = !button.disabled && hits.find((hit) => hit.action === button.action);
        return region && button.action !== "host.fullscreen" ? [{ id: `button:${index2}:${button.action}`, label: button.label, action: button.action, region }] : [];
      });
      const modes = profile.modes.filter((mode) => mode.kind !== "cycle" || count(mode) > 0);
      if (profile.volume_control) modes.push({ kind: "volume", id: "volume", label: "VOLUME" });
      const buttonWidth = Math.min(100, Math.floor((width - 30) / Math.max(1, modes.length)) - 10);
      const start = Math.floor((width - modes.length * buttonWidth - Math.max(0, modes.length - 1) * 10) / 2);
      return [...entries, ...modes.map((mode, index2) => ({
        id: `mode:${mode.id}`,
        label: mode.label,
        mode,
        region: { x: start + index2 * (buttonWidth + 10), y: height - 40, w: buttonWidth, h: 30 }
      }))];
    }
    function current(entries) {
      const entry = entries.find((item) => item.id === focused) ?? entries.find((item) => item.action === focused) ?? entries[0];
      focused = entry?.id ?? "";
      return entry;
    }
    function pad(command) {
      const pressed = { up: 12, down: 13, left: 14, right: 15, select: 0, back: 1 }[command];
      const buttons2 = Array.from({ length: 16 }, (_, index2) => ({ value: index2 === pressed ? 1 : 0 }));
      game.hudPads([{ index: 0, buttons: buttons2, axes: [] }]);
      game.hudPads([{ index: 0, buttons: buttons2.map(() => ({ value: 0 })), axes: [] }]);
    }
    function navigate(command) {
      const entries = buttons(), selectedEntry = current(entries);
      if (!selectedEntry) return false;
      const center = (r) => [r.x + r.w / 2, r.y + r.h / 2];
      const [x, y] = center(selectedEntry.region), horizontal = command === "left" || command === "right";
      const row = entries.filter((entry) => Math.abs(center(entry.region)[1] - y) < 24);
      const candidates = horizontal && row.length > 1 ? row : entries;
      let best, bestScore = Infinity;
      for (const entry of candidates) {
        if (entry === selectedEntry) continue;
        const [ex, ey] = center(entry.region), dx = ex - x, dy = ey - y;
        const primary = command === "left" ? -dx : command === "right" ? dx : command === "up" ? -dy : dy;
        const cross = horizontal ? Math.abs(dy) : Math.abs(dx);
        if (primary > 0 && primary + cross * 2 < bestScore) {
          best = entry;
          bestScore = primary + cross * 2;
        }
      }
      if (!best && profile.wrap) {
        let extreme = -Infinity;
        for (const entry of candidates) {
          if (entry === selectedEntry) continue;
          const [ex, ey] = center(entry.region), dx = ex - x, dy = ey - y;
          const opposite = command === "left" ? dx : command === "right" ? -dx : command === "up" ? dy : -dy;
          const score = opposite - (horizontal ? Math.abs(dy) : Math.abs(dx)) * 2;
          if (score > extreme) {
            best = entry;
            extreme = score;
          }
        }
      }
      if (!best) return false;
      focused = best.id;
      return true;
    }
    function input(command) {
      if (modal()) {
        pad(command);
        return true;
      }
      if (active2) {
        if (command === "back") {
          focused = `mode:${active2.id}`;
          active2 = void 0;
          return true;
        }
        if (active2.kind === "cycle") {
          const total = count(active2);
          if (!total) {
            focused = `mode:${active2.id}`;
            active2 = void 0;
            return true;
          }
          selected %= total;
          if (command === "left" || command === "right") {
            selected = (selected + (command === "left" ? -1 : 1) + total) % total;
            return true;
          }
          if (command === "select") {
            game.activate(active2.action, [selected]);
            return true;
          }
        } else if (active2.kind === "volume" && (command === "left" || command === "right")) {
          volume = Math.max(0, Math.min(4, Math.round((volume + (command === "left" ? -0.25 : 0.25)) * 100) / 100));
          return true;
        } else if (active2.kind === "action" && (command === "left" || command === "right")) {
          game.activate(active2.action, [command === "left" ? -1 : 1]);
          return true;
        }
        return false;
      }
      if (command === "back") {
        const entry2 = buttons().find((item) => item.action === profile.initial_focus);
        if (!entry2 || entry2.id === focused) return false;
        focused = entry2.id;
        return true;
      }
      if (command !== "select") return navigate(command);
      const entry = current(buttons());
      if (!entry) return false;
      if (entry.mode) {
        active2 = entry.mode;
        selected = 0;
      } else if (entry.action === "host.mute") game.muted = !game.muted;
      else if (entry.action) game.activate(entry.action);
      return true;
    }
    function overlay2(camera, time) {
      const ray = game.raycaster, { width, height } = size();
      if (profile.summary.length) {
        const summary = profile.summary.map((item) => {
          const value = stateValue(game.app.state, item.path);
          if (typeof value !== "string" && typeof value !== "number")
            throw new Error(`TV summary ${item.path} must be text or a number`);
          return `${value} ${item.label}`;
        }).join("  ").toUpperCase().slice(0, Math.max(0, Math.floor((width - 30) / 8)));
        roundedRect(ray, 6, 6, Math.min(width - 12, summary.length * 8 + 16), 20, 5, 860723);
        ray.text(summary, 14, 11, 12845032, 2);
      }
      if (modal()) return;
      const pulse = (Math.sin(time * 2) + 1) * 0.5;
      const color = Math.round(100 + pulse * 34) << 16 | Math.round(180 + pulse * 31) << 8 | Math.round(169 + pulse * 30);
      const bracket = (x, y, w, h, shade3) => {
        for (const [px, py, dx, dy] of [[x, y, 1, 1], [x + w - 1, y, -1, 1], [x, y + h - 1, 1, -1], [x + w - 1, y + h - 1, -1, -1]]) {
          ray.rect(dx > 0 ? px : px - 8, py, 9, 2, shade3);
          ray.rect(px, dy > 0 ? py : py - 8, 2, 9, shade3);
        }
      };
      const ring = (r) => {
        bracket(r.x - 5, r.y - 5, r.w + 10, r.h + 10, 1391431);
        bracket(r.x - 4, r.y - 4, r.w + 8, r.h + 8, color);
      };
      if (!active2) {
        const entries = buttons(), entry = current(entries);
        for (const item of entries.filter((item2) => item2.mode)) {
          const { x, y, w, h } = item.region, selected2 = item.id === focused;
          roundedRect(ray, x, y, w, h, 6, selected2 ? 8185036 : 3560808);
          roundedRect(ray, x + 2, y + 2, w - 4, h - 4, 5, selected2 ? 2512741 : 1587530);
          const label = item.label.toUpperCase().slice(0, Math.max(0, Math.floor((w - 8) / 8)));
          ray.text(label, x + Math.floor((w - label.length * 8) / 2), y + 10, 15858679, 2);
        }
        if (entry) {
          ring(entry.region);
          const label = entry.label.toUpperCase().slice(0, Math.max(0, Math.floor((width - 30) / 8)));
          const w = Math.min(width - 12, Math.max(100, label.length * 8 + 20));
          const x = Math.floor((width - w) / 2);
          roundedRect(ray, x, height - 67, w, 19, 5, 860723);
          ray.text(label, x + 10, height - 62, 12845032, 2);
        }
      } else {
        if (active2.kind === "cycle") {
          const total = count(active2);
          if (!total) {
            focused = `mode:${active2.id}`;
            active2 = void 0;
            return;
          }
          selected %= total;
          const target = array(active2.targets)[selected];
          if (!target || typeof target !== "object" || !["x", "y", "z"].every((key2) => {
            const value = Reflect.get(target, key2);
            return typeof value === "number" && Number.isFinite(value);
          })) throw new Error(`TV target ${active2.targets}[${selected}] must have finite x, y, z`);
          const point = ray.projectPoint(camera, target);
          if (point && point.x >= 0 && point.x < width && point.y >= 0 && point.y < height)
            ring({ x: Math.round(point.x) - 19, y: Math.round(point.y) - 19, w: 38, h: 38 });
        } else if (active2.kind === "action" && active2.bounds) {
          const { origin, extent, scale: scalePath } = active2.bounds;
          const scale = scalePath ? stateValue(game.app.state, scalePath) : 1;
          if (typeof scale !== "number" || !Number.isFinite(scale) || scale < 0)
            throw new Error(`TV bounds scale ${scalePath} must be a nonnegative number`);
          const points = [-1, 1].flatMap((x2) => [-1, 1].flatMap((y) => [0, 1].map((z) => ray.projectPoint(camera, {
            x: origin[0] + x2 * extent[0] * scale,
            y: origin[1] + y * extent[1] * scale,
            z: origin[2] + z * extent[2] * scale
          }))));
          if (points.every((point) => point !== void 0)) {
            const valid = points.filter((point) => point !== void 0);
            const left = Math.max(5, Math.floor(Math.min(...valid.map((point) => point.x))) - 8);
            const top = Math.max(5, Math.floor(Math.min(...valid.map((point) => point.y))) - 8);
            const right = Math.min(width - 5, Math.ceil(Math.max(...valid.map((point) => point.x))) + 8);
            const bottom = Math.min(height - 5, Math.ceil(Math.max(...valid.map((point) => point.y))) + 8);
            if (right - left > 20 && bottom - top > 20) ring({ x: left, y: top, w: right - left, h: bottom - top });
          }
        }
        const text = active2.kind === "cycle" ? "LEFT RIGHT: CYCLE  OK: SELECT  BACK: HUD" : active2.kind === "volume" ? "LEFT RIGHT: ADJUST  BACK: HUD" : "LEFT RIGHT: MOVE  BACK: HUD";
        const w = Math.min(width - 12, Math.max(100, text.length * 8 + 20));
        const x = Math.floor((width - w) / 2);
        roundedRect(ray, x, height - 46, w, 36, 6, 860723);
        const title = active2.kind === "volume" ? `VOLUME ${Math.round(volume * 100)}%` : active2.label.toUpperCase();
        ray.text(title.slice(0, Math.floor((w - 20) / 8)), x + 10, height - 41, 12845032, 2);
        ray.text(text.slice(0, Math.floor((w - 20) / 8)), x + 10, height - 25, 10665415, 2);
      }
    }
    return { input, overlay: overlay2, volume: () => volume, compactHud: profile.summary.length > 0 };
  }

  // src/pixel3d/index.ts
  var settings;
  function configure(config) {
    settings = config;
  }
  function bootSession(options) {
    connectSession((overrides) => {
      const sideMaps = { ...settings.sideMaps };
      for (const [id, map] of Object.entries(overrides)) {
        if (!Object.prototype.hasOwnProperty.call(sideMaps, id)) throw new Error("Unknown SideMap " + id);
        sideMaps[id] = map;
      }
      settings = { ...settings, sideMaps, persistence: void 0 };
      return boot(options, true);
    });
  }
  function boot(options, embedded = false) {
    const host = globalThis;
    host.__runeTvMusic?.(options.music);
    beginGameLoading();
    const game = new Pixel3DEngine(settings, options);
    Object.assign(globalThis, { __RunePixel3D: game, __RunePixel: game });
    if (typeof document !== "undefined") {
      let active2 = null;
      let dispose;
      const attach = () => {
        const canvas = document.querySelector(
          "canvas[data-rune-pixel-3d], canvas[data-rune-pixel]"
        );
        if (canvas === active2) return;
        dispose?.();
        active2 = canvas;
        dispose = canvas ? mount(game, canvas, embedded) : void 0;
      };
      attach();
      const observer = new MutationObserver(attach);
      observer.observe(document.documentElement, {
        childList: true,
        subtree: true
      });
      window.addEventListener(
        "pagehide",
        () => {
          observer.disconnect();
          dispose?.();
        },
        { once: true }
      );
    }
    return game;
  }
  function mount(game, canvas, embedded = false) {
    const { width, height, tickRate } = game.config;
    const keys2 = game.config.keys || {
      KeyW: "forward",
      KeyS: "back",
      KeyA: "strafe_left",
      KeyD: "strafe_right",
      ArrowLeft: "turn_left",
      ArrowRight: "turn_right",
      Space: "fire",
      KeyE: "use"
    };
    game.resizeViewport(width, height);
    canvas.width = width;
    canvas.height = height;
    const gpuToggle = document.querySelector("input[data-pixel-gpu]");
    const fps = document.querySelector("[data-pixel-fps]");
    const frameRate = document.querySelector("select[data-pixel-frame-rate]");
    const context = canvas.getContext("2d", { alpha: gpuToggle !== null });
    if (!context) throw new Error("This game needs Canvas 2D support");
    context.imageSmoothingEnabled = false;
    let image = new ImageData(
      new Uint8ClampedArray(game.raycaster.buffer.buffer),
      width,
      height
    );
    let input = {};
    let mouseFire = false;
    let pendingFire = false;
    let pendingUse = false;
    let touchFire = false, touchUse = false, moveX = 0, moveY = 0;
    let lastTouchAt = 0;
    let touch;
    let mapped;
    let lookAccumX = 0;
    let lookAccumY = 0;
    let previous = 0;
    let accumulator = 0;
    let stopped = false;
    let frameId = 0;
    let ready = false;
    let menuOpen = false;
    let fpsStart = 0, drawnFrames = 0;
    let gpu;
    let gpuLighting;
    let modelOnlyFrame = false;
    let gpuCanvas;
    let paletteColors;
    const tickMs = 1e3 / tickRate;
    let nextRenderAt;
    let overlayKey;
    const abort = new AbortController();
    const listen = (element, name2, callback) => element.addEventListener(name2, callback, { signal: abort.signal });
    const clear = (keepCommands = false) => {
      input = {};
      mouseFire = false;
      pendingFire = false;
      pendingUse = false;
      lookAccumX = 0;
      lookAccumY = 0;
      touch?.reset();
      mapped?.clear(keepCommands);
    };
    const start = () => {
      unlockAudio();
      clear();
      game.activate("start");
      previous = 0;
      accumulator = 0;
      canvas.focus();
    };
    for (const button of Array.from(document.querySelectorAll("[data-pixel-start]"))) {
      listen(button, "click", () => {
        if (game.app.state.status === "playing" && button.dataset.pixelConfirm && !window.confirm(button.dataset.pixelConfirm)) return;
        start();
      });
    }
    for (const form of Array.from(document.querySelectorAll("form[data-pixel-action]"))) {
      listen(form, "submit", (event) => {
        event.preventDefault();
        unlockAudio();
        clear();
        const action = form.dataset.pixelAction;
        const previous2 = game.app.state.status;
        const fields2 = /* @__PURE__ */ Object.create(null);
        new FormData(form).forEach((value, name2) => {
          if (typeof value === "string") fields2[name2] = value;
        });
        if (action) game.activate(action, [fields2]);
        if (game.app.state.status !== previous2) canvas.focus({ preventScroll: true });
      });
    }
    for (const button of Array.from(document.querySelectorAll("[data-pixel-action]:not(form)"))) {
      const args = JSON.parse(button.dataset.pixelArgs || "[]");
      if (!Array.isArray(args)) throw new Error("data-pixel-args must be a JSON array");
      listen(button, "click", () => {
        unlockAudio();
        const action = button.dataset.pixelAction;
        clear();
        if (action) game.activate(action, args);
        canvas.focus({ preventScroll: true });
      });
    }
    for (const button of Array.from(document.querySelectorAll("[data-pixel-pause]"))) {
      listen(button, "click", () => {
        canvas.focus();
        clear(true);
        game.paused = !game.paused;
      });
    }
    for (const button of Array.from(document.querySelectorAll("[data-pixel-restart]"))) {
      const action = game.config.restartAction;
      if (!action) throw new Error("data-pixel-restart needs Scene restart_action");
      listen(button, "click", () => {
        unlockAudio();
        clear();
        game.invoke(action);
        canvas.focus({ preventScroll: true });
      });
    }
    for (const button of Array.from(document.querySelectorAll("[data-pixel-mute]"))) {
      listen(button, "click", () => {
        unlockAudio();
        clear(true);
        game.muted = !game.muted;
        canvas.focus({ preventScroll: true });
      });
    }
    const surface = canvas.parentElement || canvas;
    const resolution = document.querySelector("select[data-pixel-resolution]");
    const palette = document.querySelector("select[data-pixel-palette]");
    const lighting = document.querySelector("select[data-pixel-lighting]");
    const fullscreen = createFullscreen(surface, () => {
      fitViewport();
      clear(true);
      touch?.update();
      mapped?.update();
    });
    function fitViewport() {
      let renderWidth = width, renderHeight = height;
      if (resolution) {
        const size = /^(\d+)x(\d+)$/.exec(resolution.value);
        if (!size) throw new Error("Pixel-3d resolution options must use WIDTHxHEIGHT");
        renderWidth = Number(size[1]);
        renderHeight = Number(size[2]);
        if (renderWidth * height !== renderHeight * width) {
          throw new Error("Pixel-3d resolution options must match the app aspect ratio");
        }
      }
      const hudScale = renderWidth / width;
      if (canvas.dataset.pixelFit === "viewport" && fullscreen.expanded()) {
        const rect = surface.getBoundingClientRect();
        const aspect = Math.max(0.25, Math.min(4, rect.width / Math.max(1, rect.height)));
        renderWidth = Math.round(Math.sqrt(renderWidth * renderHeight * aspect) / 2) * 2;
        renderHeight = Math.round(renderWidth / aspect);
      }
      game.resizeViewport(renderWidth, renderHeight, hudScale);
      if (canvas.width !== renderWidth || canvas.height !== renderHeight) {
        canvas.width = renderWidth;
        canvas.height = renderHeight;
        context.imageSmoothingEnabled = false;
        image = new ImageData(new Uint8ClampedArray(game.raycaster.buffer.buffer), renderWidth, renderHeight);
        overlayKey = void 0;
      }
      if (gpuCanvas) {
        if (gpuCanvas.width !== renderWidth) gpuCanvas.width = renderWidth;
        if (gpuCanvas.height !== renderHeight) gpuCanvas.height = renderHeight;
        gpuCanvas.style.left = `${canvas.offsetLeft}px`;
        gpuCanvas.style.top = `${canvas.offsetTop}px`;
      }
    }
    function applyPalette() {
      const value = palette?.value;
      paletteColors = value && value !== "original" ? value.split(",").map((hex) => {
        if (!/^[\da-f]{6}$/i.test(hex)) throw new Error("Pixel-3d palette options need six-digit hex colors");
        return Number.parseInt(hex, 16);
      }) : void 0;
      const paletteOutline = palette?.selectedOptions[0]?.dataset.pixelOutline === "true";
      game.raycaster.setPalette(paletteColors, paletteOutline);
      gpu?.setPalette(paletteColors);
      overlayKey = void 0;
      game.invalidateFrame();
    }
    if (resolution) {
      listen(resolution, "change", fitViewport);
      fitViewport();
    }
    if (palette) {
      listen(palette, "change", applyPalette);
      applyPalette();
    }
    function applyLighting() {
      game.raycaster.setEnhancedLighting(lighting?.value === "enhanced");
      gpu?.resetInterpolation();
      overlayKey = void 0;
      resetFps();
      game.invalidateFrame();
    }
    if (lighting) {
      const key2 = "rune-pixel-lighting-" + (game.config.persistence?.key ?? window.location.pathname);
      const saved = getStorageItem(key2);
      if (saved === "standard" || saved === "enhanced") lighting.value = saved;
      listen(lighting, "change", () => {
        applyLighting();
        setStorageItem(key2, lighting.value);
      });
      applyLighting();
    }
    function resetFps() {
      drawnFrames = 0;
      fpsStart = 0;
      nextRenderAt = void 0;
      if (fps) fps.textContent = `${gpuToggle?.checked ? "GPU" : "CPU"} \xB7 \u2014 FPS`;
    }
    if (frameRate) {
      listen(frameRate, "change", () => {
        resetFps();
        game.invalidateFrame();
      });
    }
    function cpuFallback(reason) {
      if (gpuToggle) {
        gpuToggle.checked = false;
        gpuToggle.disabled = true;
        gpuToggle.title = reason;
      }
      gpu?.dispose();
      gpuLighting?.dispose();
      gpuLighting = void 0;
      gpu = void 0;
      gpuCanvas?.remove();
      gpuCanvas = void 0;
      resetFps();
      game.invalidateFrame();
    }
    function toggleGpu() {
      if (gpuToggle?.checked && !gpu) {
        const layer2 = document.createElement("canvas");
        layer2.dataset.pixelGpuSurface = "true";
        layer2.setAttribute("aria-hidden", "true");
        layer2.style.cssText = "position:absolute;pointer-events:none";
        layer2.hidden = true;
        try {
          gpu = createWebGlRenderer(layer2, game.config.models);
          if (gpu) gpuLighting = createGpuLighting(layer2);
        } catch (error) {
          console.warn("Pixel 3D WebGL setup failed", error);
        }
        if (!gpu || !gpuLighting) {
          cpuFallback("Accelerated WebGL 2 is unavailable. Using the CPU renderer.");
          return;
        }
        gpuCanvas = layer2;
        gpu.setPalette(paletteColors);
        surface.prepend(layer2);
        fitViewport();
        listen(layer2, "webglcontextlost", () => cpuFallback("WebGL context lost. Using the CPU renderer."));
      }
      if (gpuCanvas && !gpuToggle?.checked) gpuCanvas.hidden = true;
      overlayKey = void 0;
      gpu?.resetInterpolation();
      resetFps();
      game.invalidateFrame();
    }
    if (gpuToggle) {
      listen(gpuToggle, "change", toggleGpu);
      toggleGpu();
    }
    function drawFrame(extraFrames) {
      if (gpu && gpuLighting && gpuCanvas && gpuToggle?.checked) {
        try {
          const changed = game.presentIfChanged(() => {
            const stats = game.renderState();
            const { map, world } = game.raycaster.config;
            modelOnlyFrame = !game.raycaster.enhancedLighting && !!map.sky && map.sky.below !== void 0 && !world && !stats.lights.length && !map.grid.some(Boolean) && !stats.weapon && !stats.things.some((thing) => thing.sprite || thing.title);
            if (!modelOnlyFrame) {
              game.frame((frame2) => gpuLighting.draw(frame2));
              context.clearRect(0, 0, canvas.width, canvas.height);
              overlayKey = void 0;
              return;
            }
            if (!map.sky) throw new Error("Model rendering needs a sky");
            gpu.capture(stats, map.sky, game.raycaster.fov, extraFrames);
            const hud = game.frameHud(stats);
            const key2 = JSON.stringify([hud, Array.from(game.keyboard.pressed)]);
            if (overlayKey !== key2) {
              game.raycaster.renderOverlay(hud);
              context.putImageData(image, 0, 0);
              overlayKey = key2;
            }
          });
          if (!changed && (!extraFrames || !modelOnlyFrame)) return false;
          if (modelOnlyFrame) gpu.draw(extraFrames ? accumulator / tickMs : 1, game.raycaster.outlineRadius);
          gpuCanvas.hidden = false;
          return true;
        } catch (error) {
          console.warn("Pixel 3D WebGL frame failed", error);
          cpuFallback("This scene could not use WebGL. Using the CPU renderer.");
        }
      }
      if (gpuCanvas) gpuCanvas.hidden = true;
      if (!game.frameIfChanged()) {
        if (!extraFrames) return false;
        game.frame();
      }
      context.putImageData(image, 0, 0);
      return true;
    }
    const viewportResize = new ResizeObserver(fitViewport);
    viewportResize.observe(surface);
    for (const button of Array.from(document.querySelectorAll("[data-pixel-fullscreen]"))) {
      listen(button, "click", () => {
        void fullscreen.toggle().catch(() => {
        });
      });
    }
    let pointerLockUnavailable = false;
    const activeHud = () => game.paused && game.config.pauseUi && game.app.state.status === "playing" ? game.app.state[game.config.pauseUi] : game.config.ui ? game.app.state[game.config.ui] : void 0;
    const activateHudAction = (action, args = []) => {
      unlockAudio();
      clear(true);
      if (action === "host.keyboard") {
        game.keyboard.sync(activeHud()?.keyboard);
        game.keyboard.activate(String(args[0]), (a, values) => game.activate(a, values));
        game.invalidateFrame();
        canvas.focus({ preventScroll: true });
        return;
      }
      const grid = activeHud()?.grid;
      if (grid?.closeOnActivate && grid.dismissAction && action !== grid.moveAction && action !== grid.dismissAction) {
        game.activate(grid.dismissAction);
      }
      if (action === "host.mute") {
        game.muted = !game.muted;
      } else if (action === "host.fullscreen") {
        void fullscreen.toggle().catch((error) => console.error("Pixel 3D fullscreen failed", error));
      } else {
        game.activate(action, args);
      }
      canvas.focus({ preventScroll: true });
    };
    canvas.addEventListener("keydown", (event) => {
      if (activeHud()?.keyboard) {
        if (event.ctrlKey || event.metaKey || event.altKey) return;
        game.keyboardKey(event.key, true, event.repeat);
        unlockAudio();
        clear(true);
        event.preventDefault();
        event.stopImmediatePropagation();
        return;
      }
      if (game.hudKey(event.code, true, event.repeat)) {
        unlockAudio();
        clear(true);
        if (game.consumeUiFullscreen()) void fullscreen.toggle().catch((error) => console.error("Pixel 3D fullscreen failed", error));
        event.preventDefault();
        event.stopImmediatePropagation();
        return;
      }
      const grid = activeHud()?.grid;
      if (grid?.layout !== "sidebar") return;
      let action, args = [];
      if (grid.moveAction && ["ArrowUp", "ArrowDown"].includes(event.code)) {
        action = grid.moveAction;
        args = [event.code === "ArrowUp" ? -1 : 1];
      } else if (grid.moveAction && ["Enter", "Space"].includes(event.code)) {
        const item = grid.items.find((item2) => item2.selected);
        if (item && !item.disabled) {
          action = item.action;
          args = item.args ?? [];
        }
      } else if (grid.dismissAction && ["Escape", "Backspace"].includes(event.code)) {
        action = grid.dismissAction;
      } else return;
      event.preventDefault();
      event.stopImmediatePropagation();
      if (action && (!event.repeat || ["ArrowUp", "ArrowDown"].includes(event.code))) activateHudAction(action, args);
    }, { capture: true, signal: abort.signal });
    document.addEventListener("keyup", (event) => {
      if (activeHud()?.keyboard) {
        game.keyboardKey(event.key, false);
        event.stopImmediatePropagation();
      }
    }, { capture: true, signal: abort.signal });
    const handleMenuKey = (code) => {
      const p = activeHud()?.panel;
      if (!p?.choiceActions?.length) return false;
      if ((code === "ArrowUp" || code === "KeyW") && game.hasAction("menu_move")) {
        game.invoke("menu_move", [-1]);
        return true;
      }
      if ((code === "ArrowDown" || code === "KeyS") && game.hasAction("menu_move")) {
        game.invoke("menu_move", [1]);
        return true;
      }
      if (game.paused && (code === "Enter" || code === "Space")) {
        const ca = p.choiceActions[p.selected ?? 0];
        if (ca) {
          clear(true);
          game.activate(ca.action, ca.args ?? []);
          return true;
        }
      }
      return false;
    };
    mapped = game.controls ? mountControls(canvas, game.controls, {
      state: () => game.app.state,
      playing: () => game.app.state.status === "playing",
      paused: () => game.paused,
      resume: () => {
        clear(true);
        game.paused = false;
      },
      advance: () => {
        clear();
        if (["title", "story", "escape_retry", "gameover", "won"].includes(String(game.app.state.status))) game.invoke("advance");
        else start();
      },
      fullscreen: () => {
        void fullscreen.toggle().catch(() => {
        });
      },
      interact: unlockAudio,
      lockedMouse: true,
      unlockedCanvasLook: () => pointerLockUnavailable,
      advanceInputs: ["fire", "use"],
      expanded: fullscreen.expanded,
      menuKey: handleMenuKey,
      tapToAdvance: game.config.clickToStart
    }) : void 0;
    const mappedStyle = mapped ? document.createElement("style") : void 0;
    if (mappedStyle) {
      mappedStyle.textContent = STYLE;
      document.head.append(mappedStyle);
      surface.classList.add("rune-pixel3d-surface");
    }
    touch = mapped ? void 0 : mountTouch(canvas, surface, {
      playing: () => game.app.state.status === "playing",
      paused: () => game.paused,
      interact: () => {
        lastTouchAt = Date.now();
        unlockAudio();
      },
      advance: () => {
        if (game.config.clickToStart === false && game.app.state.status !== "playing") return;
        clear();
        if (["title", "story", "escape_retry", "gameover", "won"].includes(String(game.app.state.status))) game.invoke("advance");
        else start();
      },
      resume: () => {
        clear(true);
        game.paused = false;
      },
      move: (x, y) => {
        moveX = x;
        moveY = y;
      },
      look: (delta) => {
        lookAccumX += delta;
      },
      fire: (held, pulse, cancel) => {
        touchFire = held;
        if (pulse) pendingFire = true;
        if (cancel) pendingFire = false;
      },
      use: (held, pulse, cancel) => {
        touchUse = held;
        if (pulse) pendingUse = true;
        if (cancel) pendingUse = false;
      },
      fullscreen: () => {
        void fullscreen.toggle().catch(() => {
        });
      },
      expanded: fullscreen.expanded,
      pause: () => {
        clear(true);
        game.paused = !game.paused;
      }
    });
    listen(canvas, "mousedown", ((event) => {
      if (mapped) return;
      if (Date.now() - lastTouchAt < 700 || event.button !== 0 || game.app.state.status !== "playing") return;
      unlockAudio();
      canvas.focus();
      mouseFire = true;
      pendingFire = true;
    }));
    listen(document, "mouseup", ((event) => {
      if (event.button === 0) mouseFire = false;
    }));
    listen(document, "pointerlockerror", () => {
      if (document.activeElement === canvas && game.config.mouseLook !== false) pointerLockUnavailable = true;
    });
    listen(document, "pointerlockchange", () => {
      if (document.pointerLockElement === canvas) pointerLockUnavailable = false;
      if (!game.paused && document.pointerLockElement !== canvas) {
        mouseFire = false;
        pendingFire = false;
        lookAccumX = 0;
        lookAccumY = 0;
      }
    });
    const activateHudAt = (clientX, clientY) => {
      const rect = canvas.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return false;
      const scale = resolution ? Number(resolution.value.split("x")[0]) / width : 1;
      const hudWidth = Math.floor(canvas.width / scale), hudHeight = Math.floor(canvas.height / scale);
      const cx = (clientX - rect.left) * hudWidth / rect.width;
      const cy = (clientY - rect.top) * hudHeight / rect.height;
      game.keyboard.sync(activeHud()?.keyboard);
      const regions = activeHud()?.keyboard ? game.keyboard.hits(hudWidth, hudHeight) : collectHudHitRegions(hudWidth, hudHeight, activeHud(), String(game.app.state.status ?? "playing"), game.paused);
      const hit = regions.find((r) => cx >= r.x && cx <= r.x + r.w && cy >= r.y && cy <= r.y + r.h);
      if (!hit) {
        if (activeHud()?.keyboard || activeHud()?.callout || activeHud()?.grid?.layout === "sidebar") return true;
        const path = canvas.dataset.pixelPick;
        if (path) {
          const index2 = game.pickThing(
            path,
            (clientX - rect.left) * canvas.width / rect.width,
            (clientY - rect.top) * canvas.height / rect.height
          );
          if (index2 >= 0) {
            activateHudAction(canvas.dataset.pixelPickAction, [index2]);
            return true;
          }
        }
        return false;
      }
      activateHudAction(hit.action, hit.args);
      return true;
    };
    if (canvas.dataset.pixelPick && (!canvas.dataset.pixelPickAction || !game.hasAction(canvas.dataset.pixelPickAction))) {
      throw new Error("data-pixel-pick requires a valid data-pixel-pick-action");
    }
    const dragAction = canvas.dataset.pixelDragAction;
    if (dragAction && !game.hasAction(dragAction)) throw new Error("data-pixel-drag-action requires a valid action");
    let drag;
    let suppressDragClick = false;
    let hudTouch;
    const consumesHudPointer = (clientX, clientY) => {
      const hud = activeHud();
      if (hud?.keyboard || hud?.callout || hud?.grid?.layout === "sidebar") return true;
      const rect = canvas.getBoundingClientRect(), scale = game.raycaster.hudScale;
      if (rect.width <= 0 || rect.height <= 0) return false;
      return hudButtonAt(
        hud,
        Math.floor(canvas.width / scale),
        Math.floor(canvas.height / scale),
        (clientX - rect.left) * canvas.width / scale / rect.width,
        (clientY - rect.top) * canvas.height / scale / rect.height
      );
    };
    canvas.addEventListener("mousedown", (event) => {
      if (consumesHudPointer(event.clientX, event.clientY)) event.stopImmediatePropagation();
    }, { capture: true, signal: abort.signal });
    canvas.addEventListener("pointerdown", (event) => {
      const sidebar = consumesHudPointer(event.clientX, event.clientY);
      if (dragAction && !sidebar && !game.paused && event.button === 0 && !drag) {
        drag = { id: event.pointerId, startX: event.clientX, startY: event.clientY, lastX: event.clientX, moved: false };
        suppressDragClick = false;
        canvas.setPointerCapture(event.pointerId);
      }
      if (event.pointerType === "touch") hudTouch = { id: event.pointerId, x: event.clientX, y: event.clientY, sidebar };
      if (sidebar) {
        unlockAudio();
        clear(true);
        canvas.focus({ preventScroll: true });
        event.stopImmediatePropagation();
      }
    }, { capture: true, signal: abort.signal });
    listen(canvas, "pointermove", ((event) => {
      if (!drag || drag.id !== event.pointerId) return;
      if (!drag.moved && Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) > 8) drag.moved = true;
      if (!drag.moved) return;
      const rect = canvas.getBoundingClientRect();
      if (rect.width > 0 && !game.paused && !consumesHudPointer(event.clientX, event.clientY)) {
        game.invoke(dragAction, [(event.clientX - drag.lastX) * 180 / rect.width]);
      }
      drag.lastX = event.clientX;
      event.preventDefault();
    }));
    listen(canvas, "pointercancel", () => {
      hudTouch = void 0;
      drag = void 0;
      suppressDragClick = false;
    });
    canvas.addEventListener("pointerup", (event) => {
      if (drag?.id === event.pointerId) {
        suppressDragClick = drag.moved;
        drag = void 0;
        if (canvas.hasPointerCapture(event.pointerId)) canvas.releasePointerCapture(event.pointerId);
        if (suppressDragClick) {
          hudTouch = void 0;
          if (event.pointerType === "touch") lastTouchAt = Date.now();
          event.stopImmediatePropagation();
          return;
        }
      }
      const touch2 = hudTouch;
      hudTouch = void 0;
      if (touch2?.sidebar) event.stopImmediatePropagation();
      if (event.pointerType !== "touch" || touch2?.id !== event.pointerId || Math.hypot(event.clientX - touch2.x, event.clientY - touch2.y) > 12) return;
      lastTouchAt = Date.now();
      activateHudAt(event.clientX, event.clientY);
    }, { capture: true, signal: abort.signal });
    listen(canvas, "click", ((event) => {
      if (suppressDragClick) {
        suppressDragClick = false;
        return;
      }
      if (Date.now() - lastTouchAt < 700 || mapped?.recentTouch()) return;
      unlockAudio();
      canvas.focus();
      if (activateHudAt(event.clientX, event.clientY)) return;
      if (game.app.state.status !== "playing") {
        if (game.config.clickToStart === false) return;
        if (game.app.state.status === "title" || game.app.state.status === "story" || game.app.state.status === "select" || game.app.state.status === "stage_clear" || game.app.state.status === "boss_victory") {
          const panel = activeHud()?.panel;
          if (panel?.choiceActions && panel.choiceActions.length > 1) return;
          game.invoke("advance");
          return;
        }
        start();
        return;
      }
      if (game.config.mouseLook !== false && document.pointerLockElement !== canvas) {
        if (!canvas.requestPointerLock) {
          pointerLockUnavailable = true;
          return;
        }
        try {
          canvas.requestPointerLock()?.catch(() => {
            pointerLockUnavailable = true;
          });
        } catch {
          pointerLockUnavailable = true;
        }
      }
    }));
    listen(document, "mousemove", ((event) => {
      if (mapped) return;
      if (document.pointerLockElement === canvas) {
        lookAccumX += event.movementX;
        lookAccumY += event.movementY;
      }
    }));
    listen(canvas, "keydown", ((event) => {
      if (mapped && event.code !== "Escape") return;
      if (event.code === "Escape" && !event.repeat) {
        const menu = document.querySelector("[data-pixel-menu]:not([hidden])");
        if (menu?.dataset.pixelMenuClose) {
          event.preventDefault();
          clear();
          game.activate(menu.dataset.pixelMenuClose);
          return;
        }
        if (document.pointerLockElement === canvas) {
          event.preventDefault();
          document.exitPointerLock?.();
          clear();
          return;
        }
        if (isPausableStatus(game.app.state.status) && (game.config.pauseUi || document.querySelector("[data-pixel-paused]"))) {
          event.preventDefault();
          clear(true);
          game.paused = !game.paused;
          return;
        }
        if (game.app.state.status !== "playing") {
          if (game.hasAction("back")) {
            event.preventDefault();
            clear(true);
            game.activate("back");
            return;
          }
          if (game.app.state.status !== "title" && game.config.restartAction) {
            event.preventDefault();
            clear(true);
            game.activate(game.config.restartAction);
            return;
          }
        }
      }
      unlockAudio();
      if (keys2[event.code] || ["Enter", "KeyP", "KeyM", "Space"].includes(event.code)) {
        event.preventDefault();
      }
      if (game.app.state.status !== "playing" && (event.code === "Enter" || keys2[event.code] === "fire" || keys2[event.code] === "use")) {
        if (!event.repeat) {
          clear();
          game.invoke("advance");
        }
        return;
      }
      if (keys2[event.code]) input[keys2[event.code]] = true;
      if (keys2[event.code] === "use" && !event.repeat) pendingUse = true;
      if (!event.repeat && event.code === "Escape" && document.pointerLockElement === canvas) {
        document.exitPointerLock?.();
        clear();
      }
      if (!event.repeat && event.code === "KeyP") {
        game.paused = !game.paused;
      }
      if (!event.repeat && event.code === "KeyM") {
        game.muted = !game.muted;
      }
    }));
    listen(document, "keyup", ((event) => {
      if (mapped) return;
      if (keys2[event.code]) {
        input[keys2[event.code]] = false;
      }
    }));
    listen(window, "blur", () => {
      game.flushSave();
      clear();
      game.paused = true;
    });
    listen(document, "visibilitychange", () => {
      if (document.hidden) {
        game.flushSave();
        clear();
        game.paused = true;
      }
    });
    listen(window, "focus", () => {
      if (game.app.state.status !== "playing") game.paused = false;
    });
    const frame = (now) => {
      if (stopped) return;
      if (previous) accumulator += Math.min(now - previous, tickMs * 5);
      previous = now;
      const keyboardOpen = Boolean(activeHud()?.keyboard || activeHud()?.callout || activeHud()?.grid?.layout === "sidebar");
      if (keyboardOpen) {
        clear(true);
        if (document.hasFocus() && document.activeElement === canvas && navigator.getGamepads) {
          game.hudPads(Array.from(navigator.getGamepads()));
          if (game.consumeUiFullscreen()) void fullscreen.toggle().catch((error) => console.error("Pixel 3D fullscreen failed", error));
        }
      }
      while (accumulator >= tickMs) {
        const controls = {
          ...input,
          fire: Boolean(input.fire || mouseFire || touchFire || pendingFire),
          use: Boolean(input.use || touchUse || pendingUse),
          move_x: moveX,
          move_y: moveY
        };
        pendingFire = false;
        pendingUse = false;
        controls.look_x = lookAccumX;
        controls.look_y = lookAccumY;
        lookAccumX = 0;
        lookAccumY = 0;
        game.step(keyboardOpen ? {} : mapped ? mapped.sample(1 / tickRate) : controls);
        if (game.app.state.status !== "playing") clear(true);
        accumulator -= tickMs;
      }
      touch?.update();
      mapped?.update();
      const capped = frameRate?.value === "60";
      const extraFrames = !game.paused && (capped || frameRate?.value === "display");
      const renderDue = !capped || nextRenderAt === void 0 || now + 0.5 >= nextRenderAt;
      if (capped && renderDue) {
        const deadline = nextRenderAt ?? now;
        const interval = 1e3 / 60;
        nextRenderAt = deadline + Math.max(1, Math.floor((now - deadline) / interval) + 1) * interval;
      }
      if (renderDue && drawFrame(extraFrames)) {
        drawnFrames++;
        if (!ready) {
          ready = true;
          markGameReady();
        }
      }
      if (fps) {
        if (!fpsStart) fpsStart = now;
        const seconds = (now - fpsStart) / 1e3;
        if (seconds >= 0.5) {
          const renderer = gpuCanvas && !gpuCanvas.hidden ? "GPU" : "CPU";
          fps.textContent = `${renderer} \xB7 ${game.paused ? "Paused" : `${Math.round(drawnFrames / seconds)} FPS`}`;
          fpsStart = now;
          drawnFrames = 0;
        }
      }
      const state = game.app.state;
      for (const button of Array.from(document.querySelectorAll("[data-pixel-mute]"))) {
        button.setAttribute("aria-pressed", String(game.muted));
      }
      for (const element of Array.from(document.querySelectorAll("[data-pixel-paused]"))) {
        element.hidden = !game.paused || !isPausableStatus(state.status);
      }
      for (const button of Array.from(document.querySelectorAll("[data-pixel-pause]"))) {
        button.textContent = game.paused ? "Resume / P" : "Pause / P";
      }
      for (const element of Array.from(document.querySelectorAll("[data-pixel-text], [data-pixel-disabled], [data-pixel-selected], [data-pixel-hidden]"))) {
        const resolve2 = (path) => path.split(".").reduce((v, key2) => v?.[key2], state);
        if (element.dataset.pixelText) {
          const value = resolve2(element.dataset.pixelText);
          if (value === void 0) throw new Error(`Unknown data-pixel-text state: ${element.dataset.pixelText}`);
          const text = String(value);
          if (element.textContent !== text) element.textContent = text;
        }
        if (element.dataset.pixelDisabled && element instanceof HTMLButtonElement) {
          const value = resolve2(element.dataset.pixelDisabled);
          if (typeof value !== "boolean") throw new Error("data-pixel-disabled must reference boolean state");
          element.disabled = value;
        }
        if (element.dataset.pixelSelected) {
          const value = resolve2(element.dataset.pixelSelected);
          if (typeof value !== "boolean") throw new Error("data-pixel-selected must reference boolean state");
          element.setAttribute("aria-pressed", String(value));
        }
        if (element.dataset.pixelHidden) {
          const value = resolve2(element.dataset.pixelHidden);
          if (typeof value !== "boolean") throw new Error("data-pixel-hidden must reference boolean state");
          element.hidden = value;
        }
      }
      const nextMenuOpen = document.querySelector("[data-pixel-menu]:not([hidden])") !== null;
      if (nextMenuOpen !== menuOpen) {
        clear(true);
        menuOpen = nextMenuOpen;
        if (!menuOpen) canvas.focus({ preventScroll: true });
      }
      const announce = document.querySelector("[data-pixel-status]");
      if (announce) {
        const status = game.paused ? "Paused \u2014 tap Resume or press P" : game.config.presentation ? `${game.config.presentation.title} \u2014 ${game.config.ui ? state[game.config.ui].prompt : state.message || game.config.presentation.objective}${game.saveStatus ? ` \u2014 Progress: ${game.saveStatus}` : ""}` : state.message || (state.status === "ready" ? "Click the game or press Enter to start." : "");
        if (announce.textContent !== status) {
          announce.textContent = status;
        }
      }
      if ((state.status !== "playing" || game.paused || menuOpen) && document.pointerLockElement === canvas) {
        document.exitPointerLock?.();
      }
      frameId = requestAnimationFrame(frame);
    };
    if (canvas.dataset.pixelAppFullscreen === "true" && (embedded || isStandaloneApp())) fullscreen.startStandalone();
    frame(performance.now());
    const dispose = () => {
      game.flushSave();
      stopped = true;
      game.paused = true;
      cancelAnimationFrame(frameId);
      fullscreen.dispose();
      gpu?.dispose();
      gpuLighting?.dispose();
      gpuCanvas?.remove();
      viewportResize.disconnect();
      touch?.dispose();
      mapped?.dispose();
      mappedStyle?.remove();
      if (mapped) surface.classList.remove("rune-pixel3d-surface");
      abort.abort();
      clear();
    };
    listen(window, "pagehide", dispose);
    return dispose;
  }
  return __toCommonJS(index_exports);
})();
