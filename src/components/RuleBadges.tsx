import { Badge } from "./ui";

export function RuleBadges({ rules }: { rules: string[] }) {
  return (
    <div className="flex min-w-0 flex-wrap gap-1">
      {rules.map((name, i) => (
        <Badge key={i} tone={name === "ultracode" ? "violet" : "accent"} className="max-w-full" title={name}>
          <span className="truncate leading-normal">{name}</span>
        </Badge>
      ))}
    </div>
  );
}
