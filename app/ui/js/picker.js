// Choosing folders and files. Windows has its own window for this; a phone uses phone/browse.js.
import { android } from "./device.js";
import { invoke } from "./dom.js";

const browse = (mode) => import("../phone/browse.js").then((phone) => phone.browse(mode));

/** Returns a folder's path, or null. */
export const pickFolder = () => (android ? browse("folder") : invoke("pick_folder"));

/** Returns a list of paths, empty when cancelled. `archives` limits it to one file that can be unzipped. */
export const pickFiles = (archives) => (android ? browse(archives ? "archive" : "files") : invoke("pick_files", { archives }));
