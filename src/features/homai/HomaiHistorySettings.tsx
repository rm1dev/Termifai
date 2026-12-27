import { useState } from "react";
import { toast } from "sonner";
import { clearHomaiChats, removeHomaiChat, setHomaiHistoryEnabled } from "@/lib/api/homai";
import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogTitle,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogCancel,
  AlertDialogAction,
} from "@/components/ui/alert-dialog";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { useHomaiHistory } from "./use-homai-history";

export function ConfirmHistoryRemoval({ id, onClose }: { id?: string; onClose: () => void }) {
  async function remove() {
    try {
      if (id) await removeHomaiChat(id);
      else {
        const count = await clearHomaiChats();
        toast.success(`Cleared ${count} saved chat${count === 1 ? "" : "s"}.`);
      }
    } catch (error) {
      toast.error(String(error));
    }
  }
  return (
    <AlertDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <AlertDialogContent>
        <AlertDialogTitle>{id ? "Delete this chat?" : "Clear chat history?"}</AlertDialogTitle>
        <AlertDialogDescription>
          {id
            ? "This saved conversation will be deleted."
            : "All saved chats across all hosts and local terminals will be deleted."}{" "}
          This cannot be undone.
        </AlertDialogDescription>
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <AlertDialogAction className="bg-destructive text-destructive-foreground" onClick={remove}>
            {id ? "Delete" : "Clear history"}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

export function HomaiHistorySettings() {
  const [confirm, setConfirm] = useState(false);
  const [saving, setSaving] = useState(false);
  const { status, loaded, refresh } = useHomaiHistory(() => setConfirm(false));
  async function toggle(enabled: boolean) {
    setSaving(true);
    try {
      await setHomaiHistoryEnabled(enabled);
      await refresh();
    } catch (error) {
      toast.error(String(error));
    } finally {
      setSaving(false);
    }
  }
  return (
    <Card>
      <CardHeader>
        <CardTitle className="text-base">Chat History</CardTitle>
        <CardDescription>
          Homai redacts chats locally, encrypts them with your vault key, and includes them in encrypted sync
          when configured. Turning saving off keeps existing chats.
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-4">
        <div className="flex items-center justify-between">
          <label htmlFor="save-history" className="text-sm font-medium">
            Save chat history
          </label>
          <Switch
            id="save-history"
            disabled={!loaded || saving}
            checked={status.enabled}
            onCheckedChange={toggle}
          />
        </div>
        <Button variant="destructive" size="sm" disabled={!status.unlocked} onClick={() => setConfirm(true)}>
          Clear history
        </Button>
        {loaded && !status.unlocked && (
          <p className="text-xs text-muted-foreground">
            Unlock the vault from the Hosts tab to manage saved chats.
          </p>
        )}
        {confirm && status.unlocked && <ConfirmHistoryRemoval onClose={() => setConfirm(false)} />}
      </CardContent>
    </Card>
  );
}
