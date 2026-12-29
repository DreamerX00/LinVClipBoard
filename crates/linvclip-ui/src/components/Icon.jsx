/**
 * Inline SVG icons for the app chrome.
 *
 * Emoji glyphs render at different sizes and baselines depending on the
 * platform font (Segoe UI Emoji on Windows, Noto Color Emoji on Linux), which
 * makes buttons jump between platforms. These are stroke icons on a 24×24
 * grid that inherit `currentColor` and scale with the font size.
 */

const PATHS = {
    clipboard: (
        <>
            <rect x="8" y="2.5" width="8" height="4" rx="1" />
            <path d="M16 4.5h2a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-13a2 2 0 0 1 2-2h2" />
        </>
    ),
    smile: (
        <>
            <circle cx="12" cy="12" r="9.5" />
            <path d="M8 14s1.5 2 4 2 4-2 4-2" />
            <path d="M9 9h.01M15 9h.01" />
        </>
    ),
    sigma: <path d="M18 7V4H6l6 8-6 8h12v-3" />,
    film: (
        <>
            <rect x="2.5" y="4" width="19" height="16" rx="2" />
            <path d="M7 4v16M17 4v16M2.5 9.5H7M2.5 14.5H7M17 9.5h4.5M17 14.5h4.5" />
        </>
    ),
    snippet: (
        <>
            <path d="M14.5 2.5H6a2 2 0 0 0-2 2v15a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
            <path d="M14 2.5V8h6M8 13h8M8 17h5" />
        </>
    ),
    palette: (
        <>
            <path d="M12 2.5a9.5 9.5 0 1 0 0 19c1.1 0 1.8-.8 1.8-1.7 0-.5-.2-.9-.5-1.2-.3-.3-.4-.7-.4-1.1 0-.9.7-1.7 1.7-1.7H17a4.5 4.5 0 0 0 4.5-4.5c0-4.9-4.3-8.8-9.5-8.8z" />
            <path d="M7.5 12h.01M9.5 7.5h.01M14.5 7.5h.01M17 11.5h.01" />
        </>
    ),
    search: (
        <>
            <circle cx="11" cy="11" r="7" />
            <path d="m20.5 20.5-4.5-4.5" />
        </>
    ),
    x: <path d="M18 6 6 18M6 6l12 12" />,
    settings: (
        <>
            <path d="M12.2 2.5h-.4a2 2 0 0 0-2 2v.2a2 2 0 0 1-1 1.7l-.4.3a2 2 0 0 1-2 0l-.2-.1a2 2 0 0 0-2.7.7l-.2.4a2 2 0 0 0 .7 2.7l.2.1a2 2 0 0 1 1 1.7v.5a2 2 0 0 1-1 1.8l-.2.1a2 2 0 0 0-.7 2.7l.2.4a2 2 0 0 0 2.7.7l.2-.1a2 2 0 0 1 2 0l.4.3a2 2 0 0 1 1 1.7v.2a2 2 0 0 0 2 2h.4a2 2 0 0 0 2-2v-.2a2 2 0 0 1 1-1.7l.4-.3a2 2 0 0 1 2 0l.2.1a2 2 0 0 0 2.7-.7l.2-.4a2 2 0 0 0-.7-2.7l-.2-.1a2 2 0 0 1-1-1.8v-.5a2 2 0 0 1 1-1.7l.2-.1a2 2 0 0 0 .7-2.7l-.2-.4a2 2 0 0 0-2.7-.7l-.2.1a2 2 0 0 1-2 0l-.4-.3a2 2 0 0 1-1-1.7v-.2a2 2 0 0 0-2-2z" />
            <circle cx="12" cy="12" r="3" />
        </>
    ),
    trash: (
        <>
            <path d="M3.5 6.5h17M9 6.5v-2a1.5 1.5 0 0 1 1.5-1.5h3A1.5 1.5 0 0 1 15 4.5v2" />
            <path d="M18.5 6.5 17.7 19a2 2 0 0 1-2 1.9H8.3a2 2 0 0 1-2-1.9L5.5 6.5M10 11v5.5M14 11v5.5" />
        </>
    ),
    panel: (
        <>
            <rect x="2.5" y="4" width="19" height="16" rx="2" />
            <path d="M14.5 4v16" />
        </>
    ),
    pin: (
        <>
            <path d="M12 16.5V22" />
            <path d="M8.5 3.5h7l-1 5.5 3 3.5v2h-11v-2l3-3.5z" />
        </>
    ),
    pinOff: (
        <>
            <path d="M12 16.5V22M3 3l18 18" />
            <path d="M9.2 9.2 6.5 12.5v2h8M17.5 14.2V12.5l-3-3.5 1-5.5h-7l.3 1.7" />
        </>
    ),
    lock: (
        <>
            <rect x="4.5" y="10.5" width="15" height="10.5" rx="2" />
            <path d="M8 10.5V7.5a4 4 0 0 1 8 0v3" />
        </>
    ),
    link: (
        <>
            <path d="M10 13.5a4.5 4.5 0 0 0 6.4 0l3-3a4.5 4.5 0 0 0-6.4-6.4l-1.2 1.2" />
            <path d="M14 10.5a4.5 4.5 0 0 0-6.4 0l-3 3a4.5 4.5 0 0 0 6.4 6.4l1.2-1.2" />
        </>
    ),
    folder: <path d="M3 7a2 2 0 0 1 2-2h4l2 2.5h8a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />,
    image: (
        <>
            <rect x="3" y="3.5" width="18" height="17" rx="2" />
            <circle cx="8.5" cy="9" r="1.7" />
            <path d="m21 15.5-4.5-4.5L6 20.5" />
        </>
    ),
    text: <path d="M4 6h16M4 10.5h16M4 15h10M4 19.5h13" />,
    code: <path d="m8.5 7-5 5 5 5M15.5 7l5 5-5 5" />,
    globe: (
        <>
            <circle cx="12" cy="12" r="9.5" />
            <path d="M2.5 12h19M12 2.5c2.5 2.6 3.8 5.8 3.8 9.5s-1.3 6.9-3.8 9.5c-2.5-2.6-3.8-5.8-3.8-9.5s1.3-6.9 3.8-9.5z" />
        </>
    ),
    edit: (
        <>
            <path d="M4 20h4L19.5 8.5a2.1 2.1 0 0 0-3-3L5 17z" />
            <path d="m14.5 7.5 3 3" />
        </>
    ),
    plus: <path d="M12 5v14M5 12h14" />,
    check: <path d="m4.5 12.5 5 5 10-11" />,
    chevronRight: <path d="m9 5.5 6.5 6.5L9 18.5" />,
    arrowLeft: <path d="M19.5 12h-15M11 5.5 4.5 12l6.5 6.5" />,
    refresh: (
        <>
            <path d="M20.5 12a8.5 8.5 0 0 1-14.8 5.7L3.5 15.5" />
            <path d="M3.5 12a8.5 8.5 0 0 1 14.8-5.7l2.2 2.2" />
            <path d="M20.5 3.5v5h-5M3.5 20.5v-5h5" />
        </>
    ),
    alert: (
        <>
            <path d="M10.3 3.9 2.4 17.5a2 2 0 0 0 1.7 3h15.8a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z" />
            <path d="M12 9v4.5M12 17h.01" />
        </>
    ),
    info: (
        <>
            <circle cx="12" cy="12" r="9.5" />
            <path d="M12 11v5.5M12 7.5h.01" />
        </>
    ),
    download: <path d="M12 3.5v12M6.5 10.5 12 16l5.5-5.5M4 20.5h16" />,
    external: <path d="M14 4h6v6M20 4l-9.5 9.5M18 13.5V19a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 4 19V8a1.5 1.5 0 0 1 1.5-1.5H11" />,
    qr: (
        <>
            <rect x="3.5" y="3.5" width="6.5" height="6.5" rx="1" />
            <rect x="14" y="3.5" width="6.5" height="6.5" rx="1" />
            <rect x="3.5" y="14" width="6.5" height="6.5" rx="1" />
            <path d="M14 14h2.5v2.5H14zM18 18h2.5v2.5H18zM18 14h2.5M14 18.5v2" />
        </>
    ),
    tag: (
        <>
            <path d="M3 4.5A1.5 1.5 0 0 1 4.5 3H11a2 2 0 0 1 1.4.6l8 8a2 2 0 0 1 0 2.8l-6 6a2 2 0 0 1-2.8 0l-8-8A2 2 0 0 1 3 11z" />
            <path d="M7.5 7.5h.01" />
        </>
    ),
    hash: <path d="M4.5 9h15M4.5 15h15M10 3.5 8 20.5M16 3.5l-2 17" />,
    transform: <path d="M4 7V5h11v2M9.5 5v14M7 19h5M15 13.5V12h6v1.5M18 12v7M16.5 19h3" />,
    key: (
        <>
            <circle cx="7.5" cy="15.5" r="4.5" />
            <path d="m10.7 12.3 9.8-9.8M16 7l3 3M19 4l2 2" />
        </>
    ),
    braces: <path d="M8 3.5H7a2 2 0 0 0-2 2V10a2 2 0 0 1-2 2 2 2 0 0 1 2 2v4.5a2 2 0 0 0 2 2h1M16 3.5h1a2 2 0 0 1 2 2V10a2 2 0 0 0 2 2 2 2 0 0 0-2 2v4.5a2 2 0 0 1-2 2h-1" />,
    scan: <path d="M3.5 8V5.5a2 2 0 0 1 2-2H8M16 3.5h2.5a2 2 0 0 1 2 2V8M20.5 16v2.5a2 2 0 0 1-2 2H16M8 20.5H5.5a2 2 0 0 1-2-2V16M7.5 9h9M7.5 12.5h9M7.5 16h5" />,
    keyboard: (
        <>
            <rect x="2" y="5.5" width="20" height="13" rx="2" />
            <path d="M6 9.5h.01M10 9.5h.01M14 9.5h.01M18 9.5h.01M6 13h.01M18 13h.01M9 15h6M10 13h.01M14 13h.01" />
        </>
    ),
    monitor: (
        <>
            <rect x="2.5" y="3.5" width="19" height="13" rx="2" />
            <path d="M8 20.5h8M12 16.5v4" />
        </>
    ),
    sparkles: (
        <>
            <path d="M10 3.5 11.8 9a2 2 0 0 0 1.2 1.2L18.5 12 13 13.8a2 2 0 0 0-1.2 1.2L10 20.5 8.2 15A2 2 0 0 0 7 13.8L1.5 12 7 10.2A2 2 0 0 0 8.2 9z" />
            <path d="M19 3v4M21 5h-4" />
        </>
    ),
    sliders: <path d="M4 6.5h9M17 6.5h3M4 12h3M11 12h9M4 17.5h10M18 17.5h2M15 4.5v4M9 10v4M16 15.5v4" />,
    copy: (
        <>
            <rect x="8.5" y="8.5" width="12" height="12" rx="2" />
            <path d="M5.5 15.5h-1a1.5 1.5 0 0 1-1.5-1.5V5A1.5 1.5 0 0 1 4.5 3.5H14A1.5 1.5 0 0 1 15.5 5v1" />
        </>
    ),
    play: <path d="M7 4.5v15l12-7.5z" />,
    offline: (
        <>
            <path d="M12 19.5h.01M3 3l18 18" />
            <path d="M8.5 15.8a5 5 0 0 1 6.2-.5M5 12.3a10 10 0 0 1 4.2-2.5M19 12.3a10 10 0 0 0-5-2.7M2 8.7a15 15 0 0 1 3.8-2.6M22 8.7a15 15 0 0 0-11.7-3.9" />
        </>
    ),
    rocket: (
        <>
            <path d="M5 15c-1.5 1.3-2 5-2 5s3.7-.5 5-2c.7-.8.7-2.1-.1-2.9A2.1 2.1 0 0 0 5 15z" />
            <path d="m12 14.5-3-3a22 22 0 0 1 2-4A12.8 12.8 0 0 1 22 2c0 2.7-.8 7.5-6 11a22 22 0 0 1-4 1.5z" />
            <path d="M9 11.5H4s.5-3 2-4c1.6-1.1 5 0 5 0M12 14.5v5s3-.5 4-2c1.1-1.6 0-5 0-5" />
        </>
    ),
    package: (
        <>
            <path d="M21 8 12 3 3 8v8l9 5 9-5z" />
            <path d="m3 8 9 5 9-5M12 13v8M7.5 5.5l9 5" />
        </>
    ),
    mail: (
        <>
            <rect x="2.5" y="4.5" width="19" height="15" rx="2" />
            <path d="m3 7 9 6.5L21 7" />
        </>
    ),
    phone: <path d="M21 16.5v3a2 2 0 0 1-2.2 2A19.5 19.5 0 0 1 3 5.2 2 2 0 0 1 5 3h3a2 2 0 0 1 2 1.7c.1 1 .4 1.9.7 2.8a2 2 0 0 1-.5 2.1L9 10.8a16 16 0 0 0 4.2 4.2l1.2-1.2a2 2 0 0 1 2.1-.5c.9.3 1.8.6 2.8.7a2 2 0 0 1 1.7 2z" />,
    calendar: (
        <>
            <rect x="3" y="4.5" width="18" height="16.5" rx="2" />
            <path d="M3 9.5h18M8 2.5v4M16 2.5v4" />
        </>
    ),
    server: (
        <>
            <rect x="3" y="3.5" width="18" height="7" rx="2" />
            <rect x="3" y="13.5" width="18" height="7" rx="2" />
            <path d="M7 7h.01M7 17h.01" />
        </>
    ),
    merge: <path d="M6 3.5v6a6 6 0 0 0 6 6h6M6 3.5v17M14.5 12l3.5 3.5-3.5 3.5" />,
    spinner: <path d="M12 3a9 9 0 1 0 9 9" />,
};

/**
 * @param {{ name: keyof typeof PATHS, size?: string|number, className?: string, title?: string }} props
 */
function Icon({ name, size, className = "", title, ...rest }) {
    const shape = PATHS[name];
    if (!shape) return null;
    const style = size ? { width: size, height: size } : undefined;
    return (
        <svg
            className={`icon icon-${name}${className ? " " + className : ""}`}
            style={style}
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden={title ? undefined : "true"}
            role={title ? "img" : undefined}
            focusable="false"
            {...rest}
        >
            {title && <title>{title}</title>}
            {shape}
        </svg>
    );
}

export default Icon;
