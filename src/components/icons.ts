import { createLucideIcon } from "lucide-react";

export const RecordDot = createLucideIcon("record-dot", [
  ["circle", { cx: "12", cy: "12", r: "12", fill: "currentColor", stroke: "none", opacity: "0.25", key: "disc" }],
  ["circle", { cx: "12", cy: "12", r: `${(4 * 24) / 14}`, fill: "currentColor", stroke: "none", key: "dot" }],
]);
