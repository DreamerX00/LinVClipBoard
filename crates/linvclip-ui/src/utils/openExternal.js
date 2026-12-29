import { open } from "@tauri-apps/plugin-shell";

/**
 * Open a URL (http, https, mailto) in the user's default application.
 * Always goes through the shell plugin: `window.open` inside the webview
 * either does nothing or spawns a second, chrome-less window.
 * @returns {Promise<boolean>} whether the open request was accepted
 */
export async function openExternal(url) {
    if (!url || !/^(https?:|mailto:)/i.test(url)) return false;
    try {
        await open(url);
        return true;
    } catch (err) {
        console.error("Could not open link:", err);
        return false;
    }
}
