import { BookOpen } from "lucide-react";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Switch } from "@/components/ui/switch";
import { homaiSkills } from "./skills";
import { useHomaiPreferences } from "./use-homai-preferences";
export function HomaiSkillsSettings() {
  const { disabledSkills, setDisabledSkills } = useHomaiPreferences();
  return <Card><CardHeader><CardTitle className="flex items-center gap-2 text-base"><BookOpen className="h-4 w-4 text-[var(--color-brand-green)]" />DevOps Skills</CardTitle><CardDescription>Reviewed upstream skills are bundled with Homai. Enabled skills load when relevant to your question.</CardDescription></CardHeader><CardContent className="divide-y divide-border">{homaiSkills.map(skill => <div key={skill.id} className="flex items-center justify-between gap-4 py-4 first:pt-0 last:pb-0"><div><label htmlFor={`skill-${skill.id}`} className="text-sm font-medium">{skill.name}</label><p className="mt-1 text-xs text-muted-foreground">{skill.author} · {skill.description}</p></div><Switch id={`skill-${skill.id}`} checked={!disabledSkills.includes(skill.id)} onCheckedChange={checked => setDisabledSkills(checked ? disabledSkills.filter(id => id !== skill.id) : [...disabledSkills, skill.id])} /></div>)}</CardContent></Card>;
}
