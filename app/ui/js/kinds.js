// Names, icons and short notes for everything TidyNest shows.

/** Kinds of files. The order and colours are fixed so neighbours in the bar stay easy to tell apart. */
export const FILES = {
  Pictures: { icon: "picture", color: "--pictures" },
  Videos: { icon: "video", color: "--videos" },
  Music: { icon: "music", color: "--music" },
  Documents: { icon: "document", color: "--documents" },
  Archives: { icon: "archive", color: "--archives", label: "Zip files" },
  Apps: { icon: "app", color: "--apps", label: "Setup files" },
  Other: { icon: "other", color: "--other" },
  System: { icon: "system", color: "--system", label: /Android/i.test(navigator.userAgent) ? "Android & apps" : "Windows & apps" },
};

export const label = (kind) => FILES[kind]?.label ?? kind;

const BY_EXTENSION = {
  picture: "jpg jpeg png gif bmp webp tif tiff svg heic avif",
  video: "mp4 mkv avi mov wmv flv webm m4v",
  music: "mp3 wav flac aac ogg m4a wma opus",
  document: "pdf doc docx txt rtf odt md xls xlsx csv ods ppt pptx odp epub",
  archive: "zip rar 7z tar gz bz2 xz",
  app: "exe msi apk msix appx",
};

export function fileIcon(name, isDir) {
  if (isDir) return "folder";
  const ext = name.toLowerCase().split(".").pop();
  return Object.keys(BY_EXTENSION).find((k) => BY_EXTENSION[k].split(" ").includes(ext)) ?? "document";
}

export function folderIcon(folder) {
  const top = folder.split("/")[0];
  return { Installers: "app", Projects: "code", Code: "code" }[top] ?? FILES[top]?.icon ?? "folder";
}

/** Things to clean. `section`: safe = made again by apps, look = the user's own, dev = for programmers. */
export const CLEAN = {
  temp: { title: "Temporary files", note: "Forgotten by apps", icon: "clock", section: "safe" },
  browser: { title: "Browser cache", note: "Passwords and history stay", icon: "globe", section: "safe" },
  apps: { title: "App cache", note: "Apps make it again", icon: "app", section: "safe" },
  crashes: { title: "Crash reports", note: "From apps that stopped", icon: "alert", section: "safe" },
  copies: { title: "Same file twice", note: "The newest one stays", icon: "copy", section: "look" },
  large: { title: "Big and forgotten", note: "Not opened for 6 months", icon: "heavy", section: "look" },
  installers: { title: "Old setup files", note: "Your apps stay installed", icon: "download", section: "look" },
  unfinished: { title: "Broken downloads", note: "Never finished", icon: "download", section: "look" },
  empty: { title: "Empty folders", note: "Nothing inside", icon: "folder", section: "look" },
  // Only in the diary: cleared in Settings, never listed on the Clean page.
  all_apps: { title: "Cache of all apps", icon: "app" },
  projects: { title: "Project leftovers", note: "Needs a rebuild. Built apps inside go too", icon: "code", section: "dev" },
  dev_cache: { title: "Tool downloads", note: "Downloaded again when needed", icon: "download", section: "dev" },
};
