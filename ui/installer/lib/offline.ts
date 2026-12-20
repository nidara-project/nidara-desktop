import GLib from "gi://GLib"

// The ISO supplies this entry point only with a complete target repository.
// Check the marker independently of the payload so a damaged USB fails closed.
export const OFFLINE_HELPER = "/usr/share/nidara-installer/offline/offline_install.py"
export const offline = GLib.file_test("/run/archiso", GLib.FileTest.IS_DIR)
  && GLib.file_test("/usr/share/nidara-installer/offline", GLib.FileTest.IS_DIR)
