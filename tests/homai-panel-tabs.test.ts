import { expect, test } from "bun:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { AppTab } from "../src/components/app/types";
import { TabIcon } from "../src/components/app/TabIcon";
import {
  canTabUseHomai,
  closeHomaiTab,
  isHomaiTabMounted,
  isHomaiTabOpen,
  openHomaiTab,
  removeHomaiTab,
  toggleHomaiTab,
  type HomaiTabPanels,
} from "../src/features/homai/panel-tabs";

test("opening Homai in one terminal leaves other terminals and non-terminal tabs closed", () => {
  const initial: HomaiTabPanels = {};
  const next = openHomaiTab(initial, "t-term-1");

  expect(isHomaiTabMounted(next, "t-term-1")).toBe(true);
  expect(isHomaiTabOpen(next, "t-term-1")).toBe(true);
  expect(isHomaiTabMounted(next, "t-term-2")).toBe(false);
  expect(isHomaiTabOpen(next, "t-term-2")).toBe(false);
  expect(isHomaiTabMounted(next, "t-vaults")).toBe(false);
  expect(isHomaiTabOpen(next, "t-vaults")).toBe(false);
});

test("closing one terminal's Homai panel keeps it mounted while another terminal stays open", () => {
  let panels: HomaiTabPanels = {};
  panels = openHomaiTab(panels, "t-term-1");
  panels = openHomaiTab(panels, "t-term-2");
  panels = closeHomaiTab(panels, "t-term-1");

  expect(isHomaiTabMounted(panels, "t-term-1")).toBe(true);
  expect(isHomaiTabOpen(panels, "t-term-1")).toBe(false);
  expect(isHomaiTabMounted(panels, "t-term-2")).toBe(true);
  expect(isHomaiTabOpen(panels, "t-term-2")).toBe(true);
});

test("toggleHomaiTab and removeHomaiTab operate only on the targeted tab", () => {
  let panels = toggleHomaiTab({}, "t-term-1");
  expect(isHomaiTabOpen(panels, "t-term-1")).toBe(true);

  panels = openHomaiTab(panels, "t-term-2");
  panels = toggleHomaiTab(panels, "t-term-1");
  expect(isHomaiTabOpen(panels, "t-term-1")).toBe(false);
  expect(isHomaiTabMounted(panels, "t-term-1")).toBe(true);
  expect(isHomaiTabOpen(panels, "t-term-2")).toBe(true);

  panels = removeHomaiTab(panels, "t-term-1");
  expect(isHomaiTabMounted(panels, "t-term-1")).toBe(false);
  expect(isHomaiTabOpen(panels, "t-term-1")).toBe(false);
  expect(isHomaiTabOpen(panels, "t-term-2")).toBe(true);
});

test("no-op transitions preserve object identity and ignore prototype keys", () => {
  const empty: HomaiTabPanels = {};
  expect(closeHomaiTab(empty, "t-term-1")).toBe(empty);
  expect(removeHomaiTab(empty, "t-term-1")).toBe(empty);
  expect(isHomaiTabMounted(empty, "toString")).toBe(false);
  expect(isHomaiTabOpen(empty, "toString")).toBe(false);

  const opened = openHomaiTab(empty, "t-term-1");
  expect(openHomaiTab(opened, "t-term-1")).toBe(opened);

  const closed = closeHomaiTab(opened, "t-term-1");
  expect(closeHomaiTab(closed, "t-term-1")).toBe(closed);
});

test("TabIcon distinguishes local terminal tabs only when Homai is open", () => {
  const localTerminal: AppTab = { id: "t-term", kind: "terminal", title: "Local Terminal", closable: true };

  const closedHtml = renderToStaticMarkup(createElement(TabIcon, { tab: localTerminal, homaiOpen: false }));
  expect(closedHtml).toContain("text-[var(--color-brand-green)]");
  expect(closedHtml).not.toContain("data-homai-open");
  expect(closedHtml).not.toContain("homai-animated-icon");

  const openHtml = renderToStaticMarkup(createElement(TabIcon, { tab: localTerminal, homaiOpen: true }));
  expect(openHtml).toContain('data-homai-open="true"');
  expect(openHtml).toContain("text-[var(--color-brand-green)]");
  expect(openHtml).toContain("homai-animated-icon absolute");
  expect(openHtml).toContain("relative inline-flex size-3.5");
  expect(openHtml).not.toContain("ring-1");
  expect(openHtml).toContain("text-[var(--color-brand-yellow)]");
});

test("canTabUseHomai allows terminal, SFTP, and dashboard tabs while excluding Hosts (vaults)", () => {
  expect(canTabUseHomai({ kind: "terminal" })).toBe(true);
  expect(canTabUseHomai({ kind: "sftp" })).toBe(true);
  expect(canTabUseHomai({ kind: "dashboard" })).toBe(true);
  expect(canTabUseHomai({ kind: "vaults" })).toBe(false);
  expect(canTabUseHomai(undefined)).toBe(false);
});

test("TabIcon preserves base colors and adds Homai indicator for SSH and SFTP tabs, never Hosts", () => {
  const sshTab: AppTab = { id: "t-ssh", kind: "terminal", title: "Prod", closable: true, hostId: "h-1" };
  const sftpTab: AppTab = { id: "t-sftp", kind: "sftp", title: "SFTP", closable: true };
  const vaultsTab: AppTab = { id: "t-vaults", kind: "vaults", title: "Hosts", closable: false };

  const sshHtml = renderToStaticMarkup(createElement(TabIcon, { tab: sshTab, homaiOpen: true }));
  expect(sshHtml).toContain('data-homai-open="true"');
  expect(sshHtml).toContain("text-[var(--color-brand-orange)]");
  expect(sshHtml).toContain("homai-animated-icon");

  const sftpClosed = renderToStaticMarkup(createElement(TabIcon, { tab: sftpTab, homaiOpen: false }));
  const sftpOpen = renderToStaticMarkup(createElement(TabIcon, { tab: sftpTab, homaiOpen: true }));
  expect(sftpClosed).toContain("text-[var(--color-brand-cyan)]");
  expect(sftpClosed).not.toContain("data-homai-open");
  expect(sftpOpen).toContain("text-[var(--color-brand-cyan)]");
  expect(sftpOpen).toContain('data-homai-open="true"');

  const vaultsClosed = renderToStaticMarkup(createElement(TabIcon, { tab: vaultsTab, homaiOpen: false }));
  const vaultsOpen = renderToStaticMarkup(createElement(TabIcon, { tab: vaultsTab, homaiOpen: true }));
  expect(vaultsClosed).not.toContain("data-homai-open");
  expect(vaultsClosed).not.toContain("homai-animated-icon");
  expect(vaultsOpen).not.toContain("data-homai-open");
  expect(vaultsOpen).not.toContain("homai-animated-icon");
});
