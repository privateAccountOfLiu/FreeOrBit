const base = Process.mainModule.base;
const bytes = new Uint8Array(base.readByteArray(16));
let hex = "";
for (let index = 0; index < bytes.length; index++) {
    hex += bytes[index].toString(16).padStart(2, "0");
}
console.log("FREEORBIT_DUMP_HEX:" + hex);
