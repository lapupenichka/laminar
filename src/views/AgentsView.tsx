import { Bot, Check, type LucideIcon, MessageSquareQuote, Plug, RefreshCw, Users } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { Alert, Badge, Button, CopyButton, Section } from "../components/ui";
import { useT } from "../i18n";
import { api, errorText } from "../lib/api";
import { copyWithToast, toast, toastError } from "../lib/toast";
import type { Agent, AgentsInfo, SkillView } from "../lib/types";

const ICONS: Record<Agent, LucideIcon> = { claude: Bot, shared: Users };
const ASKS = ["agents.ask1", "agents.ask2", "agents.ask3", "agents.ask4"] as const;

function Row({
  icon: Icon,
  title,
  badge,
  desc,
  path,
  action,
}: {
  icon: LucideIcon;
  title: string;
  badge?: ReactNode;
  desc: string;
  path?: string;
  action: ReactNode;
}) {
  return (
    <div className="flex items-start gap-3.5 px-4 py-3.5">
      <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-panel-2 text-muted">
        <Icon size={18} />
      </span>
      <div className="min-w-0 flex-1">
        <div className="flex h-[18px] items-center gap-2 font-medium">
          {title}
          {badge}
        </div>
        <p className="mt-1 text-[12.5px] text-muted">{desc}</p>
        {path ? <p className="mono selectable mt-1 text-[11.5px] break-all text-faint">{path}</p> : null}
      </div>
      <div className="shrink-0 pt-0.5">{action}</div>
    </div>
  );
}

function Skill({ skill, onDone }: { skill: SkillView; onDone: (v: AgentsInfo) => void }) {
  const t = useT();
  const [busy, setBusy] = useState(false);
  const { agent, state } = skill;
  const set = async (installed: boolean) => {
    setBusy(true);
    try {
      onDone(await api.setSkill(agent, installed));
      toast(t(installed ? "agents.connected" : "agents.disconnected"), "success");
    } catch (e) {
      toastError(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Row
      icon={ICONS[agent]}
      title={t(`agents.${agent}`)}
      desc={t(state === "foreign" ? "agents.foreign" : `agents.${agent}Desc`)}
      path={skill.path}
      badge={
        state === "installed" ? (
          <Badge tone="ok" icon={Check}>
            {t("agents.on")}
          </Badge>
        ) : state === "outdated" ? (
          <Badge tone="warn">{t("agents.outdated")}</Badge>
        ) : null
      }
      action={
        state === "foreign" ? null : state === "installed" ? (
          <Button variant="ghost" loading={busy} onClick={() => void set(false)}>
            {t("agents.disconnect")}
          </Button>
        ) : (
          <Button variant="primary" icon={state === "outdated" ? RefreshCw : Plug} loading={busy} onClick={() => void set(true)}>
            {t(state === "outdated" ? "agents.update" : "agents.connect")}
          </Button>
        )
      }
    />
  );
}

export function AgentsView() {
  const t = useT();
  const [info, setInfo] = useState<AgentsInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    api.agents().then(
      (v) => {
        setInfo(v);
        setError(null);
      },
      (e) => setError(errorText(e)),
    );
  }, []);
  useEffect(() => {
    load();
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [load]);

  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto max-w-[820px] space-y-4 p-6">
        <div className="px-1">
          <h1 className="text-[18px] font-semibold tracking-tight">{t("agents.title")}</h1>
          <p className="mt-1 text-muted">{t("agents.intro")}</p>
        </div>

        {error ? <Alert tone="danger">{error}</Alert> : null}

        {info ? (
          <Section title={t("agents.step1")}>
            <div className="divide-y divide-line rounded-lg border border-line">
              {info.skills.map((s) => (
                <Skill key={s.agent} skill={s} onDone={setInfo} />
              ))}
              <Row
                icon={MessageSquareQuote}
                title={t("agents.other")}
                desc={t("agents.otherDesc")}
                action={
                  <Button onClick={() => void copyWithToast(info.hint, t("agents.hintCopied"))}>{t("agents.copyHint")}</Button>
                }
              />
            </div>
          </Section>
        ) : null}

        <Section title={t("agents.step2")} desc={t("agents.step2Desc")}>
          <ul className="space-y-2">
            {ASKS.map((key) => (
              <li key={key} className="flex items-center gap-3 rounded-lg bg-sunken py-1.5 pr-1.5 pl-3.5">
                <span className="selectable min-w-0 flex-1">{t(key)}</span>
                <CopyButton text={t(key)} />
              </li>
            ))}
          </ul>
        </Section>

        {info ? (
          <Section title={t("agents.cli")} desc={t("agents.cliDesc")}>
            <div className="flex items-center gap-2 rounded-lg bg-sunken py-1.5 pr-1.5 pl-3.5">
              <code className="mono selectable min-w-0 flex-1 break-all">{info.command} help</code>
              <CopyButton text={`${info.command} help`} />
            </div>
          </Section>
        ) : null}

        <p className="px-1 pb-6 text-[12px] text-faint">{t("agents.safety")}</p>
      </div>
    </div>
  );
}
