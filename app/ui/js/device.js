// What differs between a Windows PC and an Android phone, in one place.
export const android = /Android/i.test(navigator.userAgent);
export const DEVICE = android ? "phone" : "PC";
export const BIN = android ? "bin" : "Recycle Bin";
/** A path as a person reads it: on a phone every one starts the same way, so that part is left out. */
export const shown = (path) => (android ? path.replace(/^\/storage\/emulated\/0\/?/, "") || "Phone storage" : path);
/** Provided by MainActivity.kt on phones. */
export const bridge = window.Android ?? null;
