import type { Values } from "@/lib/values";

export const BACKGROUNDS = ["#6b7b5e", "#c9b38a", "#2b3240", "#e6e6e6"];

/** Current crosshair convars (lower-case names, pending edits applied). */
export function crosshairValues(values: Values): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [name, value] of values.convars) {
    if (name.startsWith("cl_crosshair") || name.startsWith("cl_ironsight")) out[name] = value;
  }
  return out;
}

/**
 * Static crosshair drawn from the convars, in screen pixels at 1080p, scaled up.
 * Approximate: the dynamic styles are drawn at rest and the game's exact offsets may differ.
 */
export function Preview({
  values,
  background,
  small = false,
}: {
  /** Lower-case convar -> value. */
  values: Record<string, string>;
  background: string;
  small?: boolean;
}) {
  const n = (name: string, fallback = 0) => {
    const raw = values[name];
    const v = raw === undefined ? NaN : Number(raw);
    return Number.isFinite(v) ? v : fallback;
  };
  const length = n("cl_crosshair_length", 4);
  const thickness = Math.max(n("cl_crosshair_thickness", 1), 0.5);
  const gap = n("cl_crosshair_gap", 0);
  const dot = n("cl_crosshairdot") !== 0;
  const tStyle = n("cl_crosshair_t") !== 0;
  const outline = n("cl_crosshair_drawoutline");
  const color = `rgba(${n("cl_crosshaircolor_r", 0)}, ${n("cl_crosshaircolor_g", 255)}, ${n(
    "cl_crosshaircolor_b",
    0,
  )}, ${n("cl_crosshaircolor_a", 255) / 255})`;
  const outlineColor = `rgba(${n("cl_crosshairoutline_r", 0)}, ${n("cl_crosshairoutline_g", 0)}, ${n(
    "cl_crosshairoutline_b",
    0,
  )}, ${n("cl_crosshairoutline_a", 255) / 255})`;

  const size = 64;
  const c = size / 2;
  const half = thickness / 2;
  const inner = gap + 2; // distance from the centre to the start of each line
  const rects: [number, number, number, number][] = [];
  if (length > 0) {
    rects.push([c + inner, c - half, length, thickness]); // right
    rects.push([c - inner - length, c - half, length, thickness]); // left
    rects.push([c - half, c + inner, thickness, length]); // bottom
    if (!tStyle) rects.push([c - half, c - inner - length, thickness, length]); // top
  }
  if (dot) rects.push([c - half, c - half, thickness, thickness]);
  const stroke = outline > 0 ? Math.max(outline, 1) : 0;

  return (
    <svg
      viewBox={`0 0 ${size} ${size}`}
      className={(small ? "size-14" : "size-40") + " shrink-0 rounded-md border"}
      style={{ background, imageRendering: "pixelated" }}
      shapeRendering="crispEdges"
      aria-hidden
    >
      {stroke > 0 &&
        rects.map(([x, y, w, h], i) => (
          <rect
            key={`o${i}`}
            x={x - stroke}
            y={y - stroke}
            width={w + stroke * 2}
            height={h + stroke * 2}
            fill={outlineColor}
          />
        ))}
      {rects.map(([x, y, w, h], i) => (
        <rect key={i} x={x} y={y} width={w} height={h} fill={color} />
      ))}
    </svg>
  );
}
