import {
  Bell,
  Bot,
  ChartColumn,
  Clock,
  Download,
  Folder,
  Search,
  Moon,
  Settings,
  Sun,
  UserRound,
  Users,
  type LucideIcon,
} from "lucide-react";
import { useState, type ReactNode } from "react";
import { ApiError } from "../api/client";
import { useAuth } from "../auth";
import { useExportBar } from "../export-action";
import { useI18n } from "../i18n/provider";
import type { Catalog } from "../i18n/catalog";
import { translateError } from "../i18n/translate";
import type { CostMode } from "../lib/cost";
import { cn } from "../lib/cn";
import type { Route } from "../lib/route";
import type { RangePreset } from "../lib/range";
import { useTheme } from "../theme";
import { useHref, useView } from "../view";
import { BackTrail } from "./BackLink";
import { LocaleSwitch } from "./LocaleSwitch";
import { OverflowMenu } from "./OverflowMenu";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { Segmented } from "./ui/segmented";

interface NavItem {
  label: string;
  icon: LucideIcon;
  route: Route;
  active: boolean;
}

interface NavGroup {
  title: string;
  items: NavItem[];
}

function navGroups(
  route: Route,
  accountId: number,
  role: "admin" | "member",
  nav: Catalog["nav"],
): NavGroup[] {
  const groups: NavGroup[] = [];
  if (role === "admin") {
    groups.push({
      title: nav.analysis,
      items: [
        {
          label: nav.overview,
          icon: Users,
          route: { page: "overview" },
          active: route.page === "overview",
        },
        {
          label: nav.timeline,
          icon: Clock,
          route: { page: "timeline" },
          active: route.page === "timeline",
        },
        {
          label: nav.sessions,
          icon: Search,
          route: { page: "sessions" },
          active: route.page === "sessions",
        },
      ],
    });
  }
  groups.push({
    title: role === "admin" ? nav.browse : nav.analysis,
    items: [
      ...(role === "admin"
        ? [
            {
              label: nav.members,
              icon: UserRound,
              route: { page: "members" as const },
              active: route.page === "members",
            },
          ]
        : [
            {
              label: nav.timeline,
              icon: Clock,
              route: { page: "timeline" as const },
              active: route.page === "timeline",
            },
            {
              label: nav.sessions,
              icon: Search,
              route: { page: "sessions" as const },
              active: route.page === "sessions",
            },
          ]),
      {
        label: nav.projects,
        icon: Folder,
        route: { page: "projects" },
        active: route.page === "projects" || route.page === "project",
      },
      {
        label: nav.sources,
        icon: Bot,
        route: { page: "sources" },
        active: route.page === "sources",
      },
      {
        label: nav.mine,
        icon: ChartColumn,
        route: { page: "member", accountId },
        active: route.page === "member" && route.accountId === accountId,
      },
    ],
  });
  if (role === "admin") {
    groups.push({
      title: nav.admin,
      items: [
        {
          label: nav.pricing,
          icon: Settings,
          route: { page: "pricing" },
          active: route.page === "pricing",
        },
        {
          label: nav.alerts,
          icon: Bell,
          route: { page: "alerts" },
          active: route.page === "alerts",
        },
      ],
    });
  }
  return groups;
}

function Sidebar({ route }: { route: Route }) {
  const { profile, logout } = useAuth();
  const { m, locale } = useI18n();
  const [logoutBusy, setLogoutBusy] = useState(false);
  const [logoutError, setLogoutError] = useState<unknown>(null);

  async function signOut() {
    setLogoutBusy(true);
    setLogoutError(null);
    try {
      await logout();
    } catch (error) {
      setLogoutError(error instanceof ApiError ? error : new ApiError(0, "logout_failed", ""));
    } finally {
      setLogoutBusy(false);
    }
  }
  const { theme, toggle } = useTheme();
  const href = useHref();
  const groups = navGroups(route, profile.id, profile.role, m.nav);

  return (
    <aside className="flex w-full shrink-0 flex-col border-b border-sidebar-border bg-sidebar text-sidebar-foreground md:sticky md:top-0 md:h-screen md:w-[228px] md:border-r md:border-b-0">
      <div className="flex items-center gap-2.5 border-b border-sidebar-border/80 px-4 py-3.5">
        <span className="bg-brand grid size-7 shrink-0 place-items-center rounded-lg text-xs font-semibold text-white">
          {m.brand.mark}
        </span>
        <div className="min-w-0">
          <div className="truncate text-sm font-semibold leading-tight text-sidebar-accent-foreground">
            {m.brand.name}
          </div>
          <div className="truncate text-[11px] leading-tight text-sidebar-muted">
            {m.brand.team}
          </div>
        </div>
      </div>
      <nav className="flex gap-3 overflow-x-auto px-2.5 py-2.5 md:flex-1 md:flex-col md:gap-2 md:overflow-y-auto md:overflow-x-hidden">
        {groups.map((group) => (
          <div key={group.title} className="flex shrink-0 flex-col gap-0.5">
            <div className="hidden px-2.5 pt-2 pb-1 text-[10.5px] font-semibold tracking-wider uppercase text-sidebar-muted md:block">
              {group.title}
            </div>
            <div className="flex gap-1 md:flex-col">
              {group.items.map((item) => {
                const Icon = item.icon;
                return (
                  <a
                    key={item.label}
                    href={href(item.route)}
                    aria-current={item.active ? "page" : undefined}
                    className={cn(
                      "relative flex shrink-0 items-center gap-2 rounded-lg px-2.5 py-1.5 text-[13px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
                      item.active
                        ? "bg-accent font-medium text-accent-foreground before:absolute before:top-1.5 before:bottom-1.5 before:left-0 before:w-0.5 before:rounded-full before:bg-primary"
                        : "font-normal text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground",
                    )}
                  >
                    <Icon size={15} strokeWidth={1.8} aria-hidden="true" />
                    {item.label}
                  </a>
                );
              })}
            </div>
          </div>
        ))}
      </nav>
      <div className="flex items-center gap-2 border-t border-sidebar-border px-3 py-3">
        <span
          aria-hidden="true"
          className="grid size-7 shrink-0 place-items-center rounded-lg bg-accent text-xs font-semibold text-accent-foreground ring-1 ring-primary/20"
        >
          {profile.account.slice(0, 1).toUpperCase()}
        </span>
        <div className="min-w-0 flex-1">
          <div className="truncate text-[13px] font-medium leading-tight text-sidebar-accent-foreground">
            {profile.account}
          </div>
          <div className="truncate text-[11px] leading-tight text-sidebar-muted">
            {profile.role === "admin" ? m.role.admin : m.role.member}
          </div>
        </div>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          onClick={toggle}
          aria-label={theme === "dark" ? m.nav.light : m.nav.dark}
          className="size-7 text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground"
        >
          {theme === "dark" ? <Sun size={15} /> : <Moon size={15} />}
        </Button>
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={logoutBusy}
          onClick={() => void signOut()}
          className="h-7 border-sidebar-border bg-card/70 px-2 text-xs text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground"
        >
          {logoutBusy ? m.nav.loggingOut : m.nav.logout}
        </Button>
      </div>
      {logoutError ? (
        <p className="px-3 pb-2 text-xs text-destructive" role="alert">
          {translateError(logoutError, m, locale)}
        </p>
      ) : null}
    </aside>
  );
}

function TopBar({ hideRange }: { hideRange: boolean }) {
  const view = useView();
  const { actions } = useExportBar();
  const { m } = useI18n();
  const [primary, ...secondary] = actions;
  const presets: { id: RangePreset; label: string }[] = [
    { id: "7d", label: m.range.d7 },
    { id: "30d", label: m.range.d30 },
    { id: "month", label: m.range.month },
    { id: "custom", label: m.range.custom },
  ];
  const costOptions: { id: CostMode; label: string }[] = [
    { id: "unified", label: m.cost.unified },
    { id: "snapshot", label: m.cost.snapshot },
  ];
  return (
    <header className="glass sticky top-0 z-20 flex flex-wrap items-center gap-2.5 border-x-0 border-t-0 px-4 py-2.5 shadow-none md:px-7">
      {!hideRange && (
        <div className="flex flex-wrap items-center gap-2">
          <Segmented
            label={m.range.group}
            value={view.preset}
            onChange={view.setPreset}
            options={presets}
            size="compact"
          />
          {view.preset === "custom" && (
            <div className="flex items-center gap-1.5 text-xs">
              <Input
                type="date"
                aria-label={m.range.from}
                value={view.custom.fromDay}
                onChange={(e) => view.setCustom({ ...view.custom, fromDay: e.target.value })}
                className="h-7 w-auto text-xs tabular-nums"
              />
              <span className="text-muted-foreground">{m.range.until}</span>
              <Input
                type="date"
                aria-label={m.range.to}
                value={view.custom.toDay}
                onChange={(e) => view.setCustom({ ...view.custom, toDay: e.target.value })}
                className="h-7 w-auto text-xs tabular-nums"
              />
            </div>
          )}
          <span aria-hidden="true" className="hidden h-4 w-px bg-border sm:block" />
          <Segmented
            label={m.cost.group}
            value={view.mode}
            onChange={view.setMode}
            options={costOptions}
            size="compact"
          />
        </div>
      )}
      <div className="ml-auto flex items-center gap-2">
        <LocaleSwitch />
        {primary && (
          <Button
            type="button"
            variant="default"
            size="sm"
            disabled={primary.disabled}
            onClick={primary.onClick}
            className="h-8 rounded-lg px-3"
          >
            {primary.download && <Download size={14} aria-hidden="true" />}
            {primary.label}
          </Button>
        )}
        {secondary.length > 0 && <OverflowMenu actions={secondary} />}
      </div>
    </header>
  );
}

export function Layout({ route, children }: { route: Route; children: ReactNode }) {
  const hideRange =
    route.page === "session" ||
    route.page === "sessions" ||
    route.page === "alerts" ||
    route.page === "pricing";
  return (
    <BackTrail route={route}>
      <div className="flex min-h-screen flex-col md:flex-row">
        <Sidebar route={route} />
        <div className="flex min-w-0 flex-1 flex-col">
          <TopBar hideRange={hideRange} />
          <main className="min-w-0 flex-1 px-4 py-5 md:px-7">
            <div className="mx-auto flex max-w-6xl flex-col gap-4">{children}</div>
          </main>
        </div>
      </div>
    </BackTrail>
  );
}
