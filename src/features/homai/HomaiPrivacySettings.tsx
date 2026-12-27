import { ShieldCheck } from "lucide-react";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Switch } from "@/components/ui/switch";
import { useHomaiPreferences } from "./use-homai-preferences";

export function HomaiPrivacySettings() {
  const {
    shareLiveTerminal,
    setShareLiveTerminal,
    strictPrivacy,
    setStrictPrivacy,
  } = useHomaiPreferences();

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2 text-base">
          <ShieldCheck className="h-4 w-4 text-[var(--color-brand-green)]" aria-hidden="true" />
          Live Terminal Privacy
        </CardTitle>
        <CardDescription>
          Control how Homai reads sanitized terminal output. Terminal buffers stay in RAM and
          secrets are always redacted locally before leaving Termifai.
        </CardDescription>
      </CardHeader>
      <CardContent className="divide-y divide-border">
        <div className="flex items-center justify-between gap-4 py-4 first:pt-0 last:pb-0">
          <div>
            <label htmlFor="homai-setting-share-live" className="text-sm font-medium">
              Share live terminal context
            </label>
            <p className="mt-1 text-xs text-muted-foreground">
              Attach the sanitized screen and recent scrollback to each chat request and allow
              read-only buffer inspection.
            </p>
          </div>
          <Switch
            id="homai-setting-share-live"
            checked={shareLiveTerminal}
            onCheckedChange={setShareLiveTerminal}
          />
        </div>
        <div className="flex items-center justify-between gap-4 py-4 first:pt-0 last:pb-0">
          <div>
            <label htmlFor="homai-setting-strict-privacy" className="text-sm font-medium">
              Strict privacy mode
            </label>
            <p className="mt-1 text-xs text-muted-foreground">
              Also redact public IPv4 addresses and email addresses from shared terminal output and
              selections.
            </p>
          </div>
          <Switch
            id="homai-setting-strict-privacy"
            checked={strictPrivacy}
            disabled={!shareLiveTerminal}
            onCheckedChange={setStrictPrivacy}
          />
        </div>
      </CardContent>
    </Card>
  );
}
