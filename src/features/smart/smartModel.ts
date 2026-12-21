import type { ResultIconSpec, SearchResult, SmartResultBackend } from "../../types";

const SMART_ICONS: Record<string, ResultIconSpec> = {
  calculator: { type: "tile", glyph: "calculator", from: "#ffc34d", to: "#ff8a00" },
  conversion: { type: "tile", glyph: "sliders", from: "#56ccf2", to: "#2f80ed" },
  currency: { type: "tile", glyph: "bag", from: "#4be3c5", to: "#0d9488" },
};

/** Convert a backend smart result into the shared result row model. */
export function mapSmartResult(item: SmartResultBackend): SearchResult {
  return {
    id: `smart-${item.id}`,
    kind: "smart",
    title: item.title,
    subtitle: item.subtitle,
    meta: item.badge,
    target: item.id,
    icon: SMART_ICONS[item.category] ?? SMART_ICONS.calculator,
    smart: {
      category: item.category,
      badge: item.badge,
      copyValue: item.copyValue,
      status: item.status,
      statusLabel: item.statusLabel,
      detail: item.detail,
      provider: item.provider,
      rateDate: item.rateDate,
      lastSuccessAt: item.lastSuccessAt,
    },
  };
}
