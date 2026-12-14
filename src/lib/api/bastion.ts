import { call, subscribe, type UnlistenFn } from "./transport";
import type {
  BastionProviderView,
  BastionSyncResult,
  OtpChallengeEvent,
  PreparedSshLaunch,
  ProviderDescriptor,
  SaveBastionProviderRequest,
  TestProviderConnectionResult,
} from "@/components/app/types";

export const HOSTS_CHANGED_EVENT = "termifai:hosts-changed";

export function emitHostsChanged(): void {
  window.dispatchEvent(new CustomEvent(HOSTS_CHANGED_EVENT));
}

export function listBastionProviderDescriptors(): Promise<ProviderDescriptor[]> {
  return call<ProviderDescriptor[]>("bastion_list_provider_descriptors");
}

export function listBastionProviders(): Promise<BastionProviderView[]> {
  return call<BastionProviderView[]>("bastion_list_providers");
}

export function saveBastionProvider(
  request: SaveBastionProviderRequest,
): Promise<BastionProviderView> {
  return call<BastionProviderView>("bastion_save_provider", { request });
}

export function removeBastionProvider(id: string, removeSyncedHosts: boolean): Promise<void> {
  return call<void>("bastion_remove_provider", { id, removeSyncedHosts });
}

export function testBastionProviderConnection(request: {
  providerId?: string | null;
  draft?: SaveBastionProviderRequest | null;
}): Promise<TestProviderConnectionResult> {
  return call<TestProviderConnectionResult>("bastion_test_provider_connection", { request });
}

export function syncBastionProvider(providerId: string): Promise<BastionSyncResult> {
  return call<BastionSyncResult>("bastion_sync_provider", { providerId });
}

export function prepareBastionSshLaunch(
  hostId: string,
  readyMarker: string,
): Promise<PreparedSshLaunch> {
  return call<PreparedSshLaunch>("bastion_prepare_ssh_launch", { hostId, readyMarker });
}

export function submitBastionOtp(
  challengeId: string,
  code: string | null,
  cancelled: boolean,
): Promise<void> {
  return call<void>("bastion_submit_otp", { challengeId, code, cancelled });
}

export function onBastionOtpChallenge(
  handler: (challenge: OtpChallengeEvent) => void,
): Promise<UnlistenFn> {
  return subscribe<OtpChallengeEvent>("bastion:otp-challenge", (event) =>
    handler(event.payload),
  );
}

export function onBastionOtpResolved(
  handler: (challengeId: string) => void,
): Promise<UnlistenFn> {
  return subscribe<string>("bastion:otp-resolved", (event) => handler(event.payload));
}
