import { useCallback, useEffect, useRef, useState } from "react";
import { KeyRound, ShieldCheck, X } from "lucide-react";
import type { OtpChallengeEvent } from "./types";
import {
  onBastionOtpChallenge,
  onBastionOtpResolved,
  submitBastionOtp,
} from "@/lib/api/bastion";
import { InputOTP, InputOTPGroup, InputOTPSeparator, InputOTPSlot } from "@/components/ui/input-otp";

const PROVIDER_LABELS: Record<string, string> = {
  jumpserver: "JumpServer",
  boundary: "Boundary",
  teleport: "Teleport",
  cyberark: "CyberArk",
  ssh_jump_host: "Jump Host",
};

export function OtpChallengeModal() {
  const [queue, setQueue] = useState<OtpChallengeEvent[]>([]);
  const [code, setCode] = useState("");
  const [customMode, setCustomMode] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const submittingRef = useRef(false);
  const backdropMouseDownRef = useRef(false);
  const textInputRef = useRef<HTMLInputElement>(null);

  const current = queue[0] ?? null;
  const currentId = current?.challengeId ?? null;

  useEffect(() => {
    let disposed = false;
    let stopChallenge: (() => void) | undefined;
    let stopResolved: (() => void) | undefined;

    void onBastionOtpChallenge((ev) => {
      if (disposed) return;
      setQueue((prev) =>
        prev.some((c) => c.challengeId === ev.challengeId) ? prev : [...prev, ev],
      );
    }).then((fn) => {
      if (disposed) fn();
      else stopChallenge = fn;
    });

    void onBastionOtpResolved((challengeId) => {
      if (disposed) return;
      setQueue((prev) => prev.filter((c) => c.challengeId !== challengeId));
    }).then((fn) => {
      if (disposed) fn();
      else stopResolved = fn;
    });

    return () => {
      disposed = true;
      stopChallenge?.();
      stopResolved?.();
    };
  }, []);

  useEffect(() => {
    submittingRef.current = false;
    backdropMouseDownRef.current = false;
    setCode("");
    setError(null);
    setSubmitting(false);
    setCustomMode(current?.kind !== "otp");
  }, [currentId, current?.kind]);

  useEffect(() => {
    if (!current || !customMode) return;
    const timer = requestAnimationFrame(() => textInputRef.current?.focus());
    return () => cancelAnimationFrame(timer);
  }, [current, customMode]);

  const handleSubmit = useCallback(
    async (overrideValue?: string) => {
      if (!current || submittingRef.current) return;
      const value = (overrideValue ?? code).trim();
      if (!value) {
        setError("Please enter the verification code.");
        return;
      }
      submittingRef.current = true;
      setSubmitting(true);
      setError(null);
      try {
        await submitBastionOtp(current.challengeId, value, false);
        setCode("");
        setQueue((prev) => prev.filter((c) => c.challengeId !== current.challengeId));
      } catch (err) {
        setError(String(err));
      } finally {
        submittingRef.current = false;
        setSubmitting(false);
      }
    },
    [code, current],
  );

  const handleCancel = useCallback(async () => {
    if (!current) return;
    const id = current.challengeId;
    submittingRef.current = false;
    setCode("");
    setError(null);
    setQueue((prev) => prev.filter((c) => c.challengeId !== id));
    try {
      await submitBastionOtp(id, null, true);
    } catch {
      /* Challenge already resolved or expired. */
    }
  }, [current]);

  useEffect(() => {
    if (!current) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        void handleCancel();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [current, handleCancel]);

  if (!current) return null;

  const badgeLabel = PROVIDER_LABELS[current.providerKind] ?? current.providerKind;
  const showDigitSlots = current.kind === "otp" && !customMode;

  return (
    <div
      className="fixed inset-0 z-[80] flex items-center justify-center bg-black/65 backdrop-blur-sm"
      onMouseDown={(e) => {
        backdropMouseDownRef.current = e.target === e.currentTarget;
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget && backdropMouseDownRef.current) {
          backdropMouseDownRef.current = false;
          void handleCancel();
        }
      }}
    >
      <div
        className="w-[440px] max-w-[92vw] overflow-hidden rounded-xl border border-border bg-[var(--color-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-border bg-[var(--color-sidebar)] px-5 py-3">
          <div className="flex items-center gap-2">
            <ShieldCheck className="h-4 w-4 text-[var(--color-brand-orange)]" />
            <h3 className="text-sm font-semibold text-foreground">{current.title}</h3>
            <span className="rounded bg-[var(--color-surface-2)] px-1.5 py-0.5 text-[10px] font-medium text-muted-foreground">
              {badgeLabel}
            </span>
          </div>
          <button
            type="button"
            onClick={() => void handleCancel()}
            className="flex h-6 w-6 items-center justify-center rounded text-muted-foreground transition hover:bg-[var(--color-surface-2)] hover:text-foreground"
            aria-label="Cancel verification"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>

        <form
          onSubmit={(e) => {
            e.preventDefault();
            void handleSubmit();
          }}
          className="px-5 py-5"
        >
          <p className="text-sm text-foreground">{current.prompt}</p>
          {current.hint && (
            <p className="mt-1 text-xs text-muted-foreground">{current.hint}</p>
          )}

          <div className="mt-5 flex flex-col items-center">
            {showDigitSlots ? (
              <InputOTP
                maxLength={6}
                autoFocus
                value={code}
                onChange={(val) => {
                  setCode(val);
                  if (error) setError(null);
                }}
                onComplete={(val) => {
                  void handleSubmit(val);
                }}
                disabled={submitting}
              >
                <InputOTPGroup>
                  <InputOTPSlot index={0} className="h-11 w-10 bg-[var(--color-surface-2)] text-base font-mono" />
                  <InputOTPSlot index={1} className="h-11 w-10 bg-[var(--color-surface-2)] text-base font-mono" />
                  <InputOTPSlot index={2} className="h-11 w-10 bg-[var(--color-surface-2)] text-base font-mono" />
                </InputOTPGroup>
                <InputOTPSeparator />
                <InputOTPGroup>
                  <InputOTPSlot index={3} className="h-11 w-10 bg-[var(--color-surface-2)] text-base font-mono" />
                  <InputOTPSlot index={4} className="h-11 w-10 bg-[var(--color-surface-2)] text-base font-mono" />
                  <InputOTPSlot index={5} className="h-11 w-10 bg-[var(--color-surface-2)] text-base font-mono" />
                </InputOTPGroup>
              </InputOTP>
            ) : (
              <div className="flex w-full items-center gap-2 rounded-lg border border-border bg-[var(--color-surface-2)] px-3 py-2 focus-within:ring-1 focus-within:ring-[var(--color-brand-orange)]">
                <KeyRound className="h-4 w-4 shrink-0 text-muted-foreground" />
                <input
                  ref={textInputRef}
                  type={current.echo ? "text" : "password"}
                  value={code}
                  onChange={(e) => {
                    setCode(e.target.value);
                    if (error) setError(null);
                  }}
                  placeholder="Enter verification code or token"
                  autoComplete="one-time-code"
                  disabled={submitting}
                  className="w-full bg-transparent font-mono text-sm text-foreground placeholder:text-muted-foreground focus:outline-none"
                />
              </div>
            )}

            {current.kind === "otp" && (
              <button
                type="button"
                onClick={() => {
                  setCustomMode((m) => !m);
                  setCode("");
                }}
                className="mt-3 text-[11px] text-muted-foreground underline-offset-2 hover:text-foreground hover:underline"
              >
                {showDigitSlots ? "Use custom token / non-6-digit code" : "Use 6-digit OTP boxes"}
              </button>
            )}
          </div>

          {error && (
            <div className="mt-4 rounded-md border border-[oklch(0.55_0.2_25)]/40 bg-[oklch(0.55_0.2_25)]/10 px-3 py-2 text-xs text-[oklch(0.72_0.18_25)]">
              {error}
            </div>
          )}

          <div className="mt-6 flex items-center justify-between">
            <span className="text-[11px] text-muted-foreground">
              {current.providerName}
            </span>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => void handleCancel()}
                className="rounded-md px-3.5 py-1.5 text-sm font-medium text-muted-foreground transition hover:bg-[var(--color-surface-2)] hover:text-foreground"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={submitting || !code.trim()}
                className="rounded-md bg-[var(--color-brand-orange)] px-4 py-1.5 text-sm font-semibold text-[var(--color-primary-foreground)] disabled:cursor-not-allowed disabled:opacity-50 hover:enabled:opacity-90"
              >
                {submitting ? "Verifying..." : "Verify"}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}
