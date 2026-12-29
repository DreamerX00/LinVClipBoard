import { useState, useCallback } from "react";
import { HexColorPicker } from "react-colorful";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "../i18n/index.jsx";
import Icon from "./Icon.jsx";

const presets = [
    "#ff0000", "#ff8800", "#ffff00", "#00ff00", "#0088ff",
    "#0000ff", "#8800ff", "#ff00ff", "#ff0088", "#000000",
    "#888888", "#ffffff", "#cc0000", "#00aa00", "#0066cc",
];

function hexToRgb(hex) {
    const r = parseInt(hex.slice(1, 3), 16);
    const g = parseInt(hex.slice(3, 5), 16);
    const b = parseInt(hex.slice(5, 7), 16);
    return `rgb(${r}, ${g}, ${b})`;
}

function hexToHsl(hex) {
    let r = parseInt(hex.slice(1, 3), 16) / 255;
    let g = parseInt(hex.slice(3, 5), 16) / 255;
    let b = parseInt(hex.slice(5, 7), 16) / 255;
    const max = Math.max(r, g, b), min = Math.min(r, g, b);
    let h, s, l = (max + min) / 2;
    if (max === min) {
        h = s = 0;
    } else {
        const d = max - min;
        s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
        switch (max) {
            case r: h = ((g - b) / d + (g < b ? 6 : 0)) / 6; break;
            case g: h = ((b - r) / d + 2) / 6; break;
            default: h = ((r - g) / d + 4) / 6; break;
        }
    }
    return `hsl(${Math.round(h * 360)}, ${Math.round(s * 100)}%, ${Math.round(l * 100)}%)`;
}

function ColorPicker({ onToast }) {
    const { t } = useTranslation();
    const [color, setColor] = useState("#1e88e5");
    const [format, setFormat] = useState("hex");
    const [history, setHistory] = useState(() => {
        try {
            const stored = JSON.parse(localStorage.getItem("color_history") || "[]");
            return Array.isArray(stored) ? stored : [];
        } catch { return []; }
    });

    const formatColor = useCallback((c, fmt) => {
        if (fmt === "rgb") return hexToRgb(c);
        if (fmt === "hsl") return hexToHsl(c);
        return c;
    }, []);

    const currentFormatted = formatColor(color, format);

    const handleCopy = async () => {
        try {
            await invoke("paste_raw_text", { text: currentFormatted });
            const updated = [color, ...history.filter((h) => h !== color)].slice(0, 20);
            setHistory(updated);
            localStorage.setItem("color_history", JSON.stringify(updated));
            onToast(`${t("clipboard.copied")} ${currentFormatted}`, "success");
        } catch {
            onToast(t("clipboard.copy_failed"), "error");
        }
    };

    const swatches = history.filter((c) => /^#[0-9a-f]{6}$/i.test(c));

    return (
        <div className="color-picker scroll-area">
            <div className="color-picker-main">
                <HexColorPicker color={color} onChange={setColor} />
            </div>
            <div className="color-side">
                <div className="color-preview-row">
                    <span className="color-swatch" style={{ background: color }} />
                    <span className="color-value">{currentFormatted}</span>
                </div>
                <div className="color-controls">
                    <div className="segmented" role="radiogroup" aria-label={t("colors.format")}>
                        {["hex", "rgb", "hsl"].map((f) => (
                            <button
                                type="button"
                                key={f}
                                role="radio"
                                aria-checked={format === f}
                                className={`segmented-btn${format === f ? " active" : ""}`}
                                onClick={() => setFormat(f)}
                            >
                                {f.toUpperCase()}
                            </button>
                        ))}
                    </div>
                    <button type="button" className="btn btn-primary" onClick={handleCopy}>
                        <Icon name="copy" /> {t("context.copy")}
                    </button>
                </div>
                <div className="color-swatch-grid" role="group" aria-label={t("colors.presets")}>
                    {presets.map((c) => (
                        <button
                            type="button"
                            key={c}
                            className={`color-dot${c === color ? " active" : ""}`}
                            style={{ background: c }}
                            onClick={() => setColor(c)}
                            title={c}
                            aria-label={c}
                        />
                    ))}
                </div>
                {swatches.length > 0 && (
                    <>
                        <h3 className="section-label">{t("emoji.recent")}</h3>
                        <div className="color-swatch-grid">
                            {swatches.map((c) => (
                                <button
                                    type="button"
                                    key={c}
                                    className={`color-dot${c === color ? " active" : ""}`}
                                    style={{ background: c }}
                                    onClick={() => setColor(c)}
                                    title={c}
                                    aria-label={c}
                                />
                            ))}
                        </div>
                    </>
                )}
            </div>
        </div>
    );
}

export default ColorPicker;
