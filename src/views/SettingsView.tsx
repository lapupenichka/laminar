import clsx from "clsx";
import { FolderOpen, Languages, Monitor, Moon, RotateCw, Sun } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { ConnectSnippets } from "../components/ConnectSnippets";
import { Alert, Button, Section, Segmented, Switch } from "../components/ui";
import { useLang, useT } from "../i18n";
import { api } from "../lib/api";
import { saveConfig } from "../lib/draft";
import { fmtBytes, fmtInt } from "../lib/format";
import { type Lang, type ThemePref, setLang, setTheme, usePrefs } from "../lib/prefs";
import { applyProxy, useApp } from "../lib/store";
import { toast, toastError } from "../lib/toast";

function Field({ label, help, children, error }: { label: string; help?: string; children: ReactNode; error?: string | null }) {
  return (
    <div className="grid grid-cols-[200px_1fr] items-start gap-4">
      <div className="pt-1.5 font-medium">{label}</div>
      <div className="min-w-0">
        {children}
        {error || help ? <div className={clsx("mt-1.5 text-[12px]", error ? "text-danger" : "text-muted")}>{error || help}</div> : null}
      </div>
    </div>
  );
}

function EnvNote({ names }: { names: string[] }) {
  const t = useT();
  const env = useApp((s) => s.envOverrides);
  const vars = names.filter((v) => env.includes(v));
  return vars.length ? <div className="text-[12px] text-warn">{t("settings.envOverride", { vars: vars.join(", ") })}</div> : null;
}

function validListen(s: string): boolean {
  const [, ip, port] = /^(\d{1,3}(?:\.\d{1,3}){3}|\[[0-9a-fA-F:.]+\]):(\d{1,5})$/.exec(s.trim()) ?? [];
  return !!ip && Number(port) <= 65535 && (ip.startsWith("[") || ip.split(".").every((n) => Number(n) <= 255));
}

function validUpstream(s: string): boolean {
  try {
    const u = new URL(s.trim());
    return (u.protocol === "http:" || u.protocol === "https:") && !u.search && !u.hash;
  } catch {
    return false;
  }
}

function ProxySection() {
  const t = useT();
  const status = useApp((s) => s.status);
  const [typed, setTyped] = useState<{ listen: string; upstream: string } | null>(null);
  const [busy, setBusy] = useState(false);

  const { listen, upstream } = typed ?? status;
  const listenOk = validListen(listen);
  const upstreamOk = validUpstream(upstream);
  const changed = listen.trim() !== status.listen || upstream.trim().replace(/\/+$/, "") !== status.upstream;
  const exposed = listenOk && !/^(127\.|\[::1\])/.test(listen.trim());

  const apply = async () => {
    setBusy(true);
    try {
      const { listen: addr } = await applyProxy(listen, upstream);
      setTyped(null);
      toast(t("settings.proxyApplied", { addr }), "success");
    } catch (e) {
      toastError(e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Section title={t("settings.proxy")} desc={t("settings.proxyDesc")}>
      {status.state === "failed" ? <Alert tone="danger">{status.error}</Alert> : null}
      <Field label={t("settings.listen")} help={t("settings.listenHelp")} error={listen && !listenOk ? t("settings.listenInvalid") : null}>
        <input
          className="field mono"
          value={listen}
          spellCheck={false}
          aria-invalid={!listenOk}
          onChange={(e) => setTyped({ listen: e.target.value, upstream })}
        />
        {exposed ? <div className="mt-1.5 text-[12px] text-warn">{t("settings.listenExposed")}</div> : null}
      </Field>
      <Field label={t("settings.upstream")} help={t("settings.upstreamHelp")} error={upstream && !upstreamOk ? t("settings.upstreamInvalid") : null}>
        <input
          className="field mono"
          value={upstream}
          spellCheck={false}
          aria-invalid={!upstreamOk}
          onChange={(e) => setTyped({ listen, upstream: e.target.value })}
        />
      </Field>
      <EnvNote names={["LAMINAR_LISTEN", "LAMINAR_UPSTREAM"]} />
      <div className="flex justify-end gap-2">
        {changed ? (
          <Button variant="ghost" onClick={() => setTyped(null)}>
            {t("common.reset")}
          </Button>
        ) : null}
        <Button
          variant={changed || status.state === "failed" ? "primary" : "secondary"}
          icon={RotateCw}
          loading={busy}
          disabled={!listenOk || !upstreamOk}
          onClick={apply}
        >
          {changed ? t("settings.apply") : t("settings.restart")}
        </Button>
      </div>
    </Section>
  );
}

const RECORDS = { min: 10, max: 100_000 };
const BUDGET = { min: 16, max: 65_536 };
const within = (n: number, { min, max }: typeof RECORDS) => n >= min && n <= max;

function NumberInput({ value, onChange, unit }: { value: string; onChange: (v: string) => void; unit: string }) {
  return (
    <div className="flex items-center gap-2">
      <input className="field tnum w-32" inputMode="numeric" value={value} onChange={(e) => onChange(e.target.value.replace(/\D/g, ""))} />
      <span className="text-muted">{unit}</span>
    </div>
  );
}

function CaptureSection() {
  const t = useT();
  const lang = useLang();
  const { max_records, memory_budget_mb, capture_on_start } = useApp((s) => s.config.proxy);
  const stats = useApp((s) => s.stats);
  const [records, setRecords] = useState("");
  const [budget, setBudget] = useState("");
  const [onStart, setOnStart] = useState(capture_on_start);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setRecords(String(max_records));
    setBudget(String(memory_budget_mb));
    setOnStart(capture_on_start);
  }, [max_records, memory_budget_mb, capture_on_start]);

  const typed = { max_records: Number(records), memory_budget_mb: Number(budget), capture_on_start: onStart };
  const recordsOk = within(typed.max_records, RECORDS);
  const budgetOk = within(typed.memory_budget_mb, BUDGET);
  const changed =
    typed.max_records !== max_records || typed.memory_budget_mb !== memory_budget_mb || typed.capture_on_start !== capture_on_start;
  const range = ({ min, max }: typeof RECORDS) => t("settings.range", { min: fmtInt(min, lang), max: fmtInt(max, lang) });

  const save = async () => {
    setBusy(true);
    try {
      const error = await saveConfig((c) => ({ ...c, proxy: { ...c.proxy, ...typed } }));
      if (error) toast(error, "error");
      else toast(t("settings.saved"), "success");
    } catch (e) {
      toastError(e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Section title={t("settings.capture")} desc={t("settings.captureDesc")}>
      <Field label={t("settings.maxRecords")} error={recordsOk ? null : range(RECORDS)}>
        <NumberInput value={records} onChange={setRecords} unit={t("settings.requestsUnit")} />
      </Field>
      <Field
        label={t("settings.budget")}
        help={t("settings.usage", { mem: fmtBytes(stats.mem_bytes), raw: fmtBytes(stats.raw_bytes) })}
        error={budgetOk ? null : range(BUDGET)}
      >
        <NumberInput value={budget} onChange={setBudget} unit="MB" />
      </Field>
      <Field label={t("settings.captureOnStart")} help={t("settings.captureOnStartHelp")}>
        <div className="pt-1">
          <Switch checked={onStart} onChange={setOnStart} />
        </div>
      </Field>
      <EnvNote names={["LAMINAR_MAX_LOG", "LAMINAR_START_PAUSED"]} />
      <div className="flex justify-end">
        <Button variant="primary" disabled={!changed || !recordsOk || !budgetOk} loading={busy} onClick={save}>
          {t("common.save")}
        </Button>
      </div>
    </Section>
  );
}

export function SettingsView() {
  const t = useT();
  const theme = usePrefs((s) => s.theme);
  const lang = usePrefs((s) => s.lang);
  const configPath = useApp((s) => s.configPath);
  const version = useApp((s) => s.version);
  const platform = useApp((s) => s.platform);
  const reveal = platform === "macos" ? t("settings.revealMac") : platform === "windows" ? t("settings.revealWin") : t("settings.revealLinux");

  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto max-w-[820px] space-y-4 p-6">
        <h1 className="px-1 text-[18px] font-semibold tracking-tight">{t("nav.settings")}</h1>

        <Section title={t("settings.appearance")}>
          <Field label={t("settings.language")}>
            <Segmented<Lang>
              value={lang}
              onChange={setLang}
              options={[
                { value: "en", label: "English", icon: Languages },
                { value: "ru", label: "Русский" },
              ]}
            />
          </Field>
          <Field label={t("settings.theme")}>
            <Segmented<ThemePref>
              value={theme}
              onChange={setTheme}
              options={[
                { value: "system", label: t("settings.themeSystem"), icon: Monitor },
                { value: "dark", label: t("settings.themeDark"), icon: Moon },
                { value: "light", label: t("settings.themeLight"), icon: Sun },
              ]}
            />
          </Field>
        </Section>

        <ProxySection />

        <Section title={t("settings.connect")} desc={t("settings.connectDesc")}>
          <ConnectSnippets />
        </Section>

        <CaptureSection />

        <Section title={t("settings.configFile")} desc={t("settings.configDesc")}>
          <div className="flex items-center gap-3">
            <code className="mono selectable min-w-0 flex-1 truncate rounded-lg bg-sunken px-3 py-2" title={configPath}>
              {configPath}
            </code>
            <Button icon={FolderOpen} onClick={() => api.revealConfig().catch(toastError)}>
              {reveal}
            </Button>
          </div>
        </Section>

        <section className="px-1 pt-2 pb-6 text-[12px] text-faint">
          laminar {version} · {platform} · {t("settings.privacy")}
        </section>
      </div>
    </div>
  );
}
