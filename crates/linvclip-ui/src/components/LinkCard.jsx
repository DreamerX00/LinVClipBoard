import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openExternal } from "../utils/openExternal.js";

/** A link that opens in the default browser instead of inside the webview. */
function ExternalLink({ url, className }) {
    return (
        <a
            href={url}
            className={className}
            onClick={(e) => {
                e.preventDefault();
                openExternal(url);
            }}
        >
            {url}
        </a>
    );
}

/**
 * Displays an Open-Graph link preview card for a URL.
 * Fetches title, description, image, site name, and favicon from the backend.
 */
function LinkCard({ url }) {
    const [result, setResult] = useState({ url: null, data: null, error: false });

    useEffect(() => {
        let cancelled = false;
        invoke("fetch_link_preview", { url })
            .then((d) => { if (!cancelled) setResult({ url, data: d || {}, error: false }); })
            .catch(() => { if (!cancelled) setResult({ url, data: null, error: true }); });
        return () => { cancelled = true; };
    }, [url]);

    const current = result.url === url ? result : { data: null, error: false };

    if (current.error) {
        return (
            <div className="link-card">
                <div className="link-card-body">
                    <ExternalLink url={url} className="link-card-url" />
                </div>
            </div>
        );
    }

    const { data } = current;
    if (!data) {
        return (
            <div className="link-card link-card-loading">
                <div className="spinner spinner-sm" />
                <span className="link-card-url">{url}</span>
            </div>
        );
    }

    return (
        <div className="link-card">
            {data.image && (
                <div className="link-card-image">
                    <img src={data.image} alt="" loading="lazy" />
                </div>
            )}
            <div className="link-card-body">
                {(data.favicon || data.site_name) && (
                    <div className="link-card-header">
                        {data.favicon && <img className="link-card-favicon" src={data.favicon} alt="" />}
                        {data.site_name && <span className="link-card-site">{data.site_name}</span>}
                    </div>
                )}
                {data.title && <h3 className="link-card-title">{data.title}</h3>}
                {data.description && <p className="link-card-desc">{data.description}</p>}
                <ExternalLink url={url} className="link-card-url" />
            </div>
        </div>
    );
}

export default LinkCard;
