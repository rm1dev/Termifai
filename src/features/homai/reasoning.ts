import type { HomaiModel } from "@/lib/api/homai";

export function effortLabel(level: string) {
  if (!level) return "Default";
  if (level === "xhigh") return "Extra high";
  return level[0].toUpperCase() + level.slice(1);
}

export type PickerModel = HomaiModel & {
  variants?: Map<string, string>;
  selectedVariant?: string;
};

// Antigravity's session/set_model takes the full variant ID. Keep that ID in
// preferences so existing selections work even before discovery finishes.
export function antigravityModels(models: HomaiModel[], selected: string): PickerModel[] {
  const groups = new Map<string, PickerModel & { variants: Map<string, string> }>();
  const result: PickerModel[] = [];
  const order = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];
  for (const model of models) {
    const match = /^(.*) \((\w+)\)$/.exec(model.name);
    const level = match?.[2].toLowerCase();
    if (!match || !level || !order.includes(level) || !model.id.endsWith(`-${level}`)) {
      result.push(model);
      continue;
    }
    const base = model.id.slice(0, -level.length - 1);
    let group = groups.get(base);
    if (!group) {
      group = { ...model, name: match[1], variants: new Map(), selectedVariant: level };
      groups.set(base, group);
      result.push(group);
    }
    group.variants.set(level, model.id);
    if (model.id === selected || (model.isDefault && group.id !== selected)) {
      group.id = model.id;
      group.selectedVariant = level;
    }
  }
  for (const group of groups.values()) {
    group.reasoningEfforts = order.filter(level => group.variants.has(level));
  }
  return result;
}
