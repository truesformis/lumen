import type { ResultIconSpec, SearchResult, SmartResultBackend } from "../../types";

const SMART_ICONS: Record<string, ResultIconSpec> = {
  calculator: { type: "tile", glyph: "calculator", from: "#ffc34d", to: "#ff8a00" },
  conversion: { type: "tile", glyph: "sliders", from: "#56ccf2", to: "#2f80ed" },
  currency: { type: "tile", glyph: "bag", from: "#4be3c5", to: "#0d9488" },
};

const COMMAND_ICONS: Record<string, ResultIconSpec> = {};

function commandIcon(name: string): ResultIconSpec {
  if (!COMMAND_ICONS[name]) {
    COMMAND_ICONS[name] = { type: "command", icon: name };
  }
  return COMMAND_ICONS[name];
}

/** Convert a backend smart result into the shared result row model. */
export function mapSmartResult(item: SmartResultBackend): SearchResult {
  return {
    id: `smart-${item.id}`,
    kind: "smart",
    title: item.title,
    subtitle: item.subtitle,
    meta: item.badge,
    target: item.id,
    icon:
      item.category === "command"
        ? commandIcon(item.command?.icon ?? "terminal")
        : (SMART_ICONS[item.category] ?? SMART_ICONS.calculator),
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
      command: item.command ?? null,
    },
  };
}
