import { invoke } from "@tauri-apps/api/core";

/**
 * Image thumbnails for the list, cached by item id so the periodic refresh
 * (and re-mounting rows) never asks the backend for the same image twice.
 */

export const THUMB_SIZE = 256;
const MAX_ENTRIES = 300;

const cache = new Map(); // id -> data URL
const pending = new Map(); // id -> Promise<string>

export function getCachedThumbnail(id) {
    return cache.get(id) ?? null;
}

export function loadThumbnail(item) {
    const hit = cache.get(item.id);
    if (hit) return Promise.resolve(hit);
    const running = pending.get(item.id);
    if (running) return running;
    const request = invoke("get_image_base64", { path: item.content, maxSize: THUMB_SIZE })
        .then((src) => {
            if (cache.size >= MAX_ENTRIES) cache.delete(cache.keys().next().value);
            cache.set(item.id, src);
            return src;
        })
        .finally(() => pending.delete(item.id));
    pending.set(item.id, request);
    return request;
}

export function forgetThumbnail(id) {
    cache.delete(id);
}

/** Test helper. */
export function clearThumbnailCache() {
    cache.clear();
    pending.clear();
}
