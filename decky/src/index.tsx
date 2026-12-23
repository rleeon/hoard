import { Field, PanelSection, PanelSectionRow, staticClasses } from "@decky/ui";
import {
  addEventListener,
  definePlugin,
  removeEventListener,
  toaster,
} from "@decky/api";
import { useCallback, useEffect, useState } from "react";
import { FaSave } from "react-icons/fa";
import { getAccountSummary, getUpdateStatus, listDevices, listLibrary, refresh } from "./api";
import type {
  AccountSummary,
  DeviceInfo,
  Item,
  Notice,
  Route,
  ScanNote,
  State,
  UpdateState,
} from "./types";
import { DetectView } from "./views/DetectView";
import { GameDetailView } from "./views/GameDetailView";
import { GamesView } from "./views/GamesView";
import { HomeView } from "./views/HomeView";
import { LoginView } from "./views/LoginView";
import { RecentView } from "./views/RecentView";
import { SyncSettingsView } from "./views/SyncSettingsView";
import { SystemView } from "./views/SystemView";
import { VersionsView } from "./views/VersionsView";

function Content() {
  const [state, setState] = useState<State | null>(null);
  const [failed, setFailed] = useState("");
  const [route, setRoute] = useState<Route>({ view: "home" });
  const [scanNote, setScanNote] = useState<ScanNote | null>(null);
  const [update, setUpdate] = useState<UpdateState | null>(null);
  const [account, setAccount] = useState<AccountSummary | null>(null);
  const [alertCount, setAlertCount] = useState(0);
  const [otherPlaying, setOtherPlaying] = useState<DeviceInfo[]>([]);

  const load = useCallback(() => {
    refresh()
      .then((s) => {
        setState(s);
        setScanNote(s.scan ?? null);
        setFailed("");
      })
      .catch((e) => setFailed(String(e)));
  }, []);

  const loadHomeExtras = useCallback((connected: boolean, running: boolean) => {
    if (!connected) {
      setUpdate(null);
      setAccount(null);
      setAlertCount(0);
      setOtherPlaying([]);
      return;
    }
    void getUpdateStatus().then((res) => {
      if (res.ok && res.update) setUpdate(res.update);
    });
    void listLibrary().then((res) => {
      if (res.ok) {
        const severe = (res.findings ?? []).filter((f) => f.severity !== "notice");
        setAlertCount(severe.length);
      }
    });
    if (running) {
      void getAccountSummary().then((res) => {
        if (res.ok && res.summary) setAccount(res.summary);
      });
      void listDevices().then((res) => {
        if (res.ok && res.devices) {
          setOtherPlaying(
            res.devices.filter((d) => !d.this_device && d.online && d.playing.length > 0),
          );
        }
      });
    } else {
      setAccount(null);
      setOtherPlaying([]);
    }
  }, []);

  useEffect(() => {
    load();
    const onState = addEventListener<[State]>("hoard_state", (s) => {
      setState(s);
      if (s.scan !== undefined) setScanNote(s.scan ?? null);
    });
    const onEvent = addEventListener<[Item]>("hoard_event", load);
    const onScan = addEventListener<[ScanNote]>("hoard_scan", setScanNote);
    return () => {
      removeEventListener("hoard_state", onState);
      removeEventListener("hoard_event", onEvent);
      removeEventListener("hoard_scan", onScan);
    };
  }, [load]);

  useEffect(() => {
    if (!state) return;
    loadHomeExtras(state.connected, state.running);
  }, [state?.connected, state?.running, state?.watched, route.view, loadHomeExtras]);

  if (!state) {
    return (
      <PanelSection>
        <PanelSectionRow>
          <Field
            label={failed ? "The plugin is not responding" : "Loading"}
            description={failed}
          />
        </PanelSectionRow>
      </PanelSection>
    );
  }

  switch (route.view) {
    case "games":
      return (
        <GamesView
          state={state}
          onBack={() => setRoute({ view: "home" })}
          onNavigate={setRoute}
        />
      );
    case "game":
      return (
        <GameDetailView
          state={state}
          saveId={route.saveId}
          onBack={() => setRoute({ view: "games" })}
          onNavigate={setRoute}
          onRefresh={load}
        />
      );
    case "versions":
      return (
        <VersionsView
          saveId={route.saveId}
          title={route.title}
          localVersion={route.localVersion}
          onBack={() => setRoute({ view: "game", saveId: route.saveId })}
          onRestored={load}
        />
      );
    case "detect":
      return (
        <DetectView
          state={state}
          scanNote={scanNote}
          onBack={() => setRoute({ view: "home" })}
          onRefresh={load}
        />
      );
    case "settings":
      return <SyncSettingsView state={state} onBack={() => setRoute({ view: "home" })} />;
    case "system":
      return (
        <SystemView
          state={state}
          onBack={() => setRoute({ view: "home" })}
          onNavigate={setRoute}
          onRefresh={load}
        />
      );
    case "login":
      return (
        <LoginView
          onBack={() => setRoute({ view: "home" })}
          onSignedIn={() => {
            load();
            setRoute({ view: "home" });
          }}
        />
      );
    case "recent":
      return <RecentView state={state} onBack={() => setRoute({ view: "home" })} />;
    default:
      return (
        <HomeView
          state={state}
          account={account}
          alertCount={alertCount}
          otherPlaying={otherPlaying}
          update={update}
          onNavigate={setRoute}
          onRefresh={load}
        />
      );
  }
}

export default definePlugin(() => {
  const listener = addEventListener<[Notice]>("hoard_notice", (notice) => {
    toaster.toast({
      title: notice.title,
      body: notice.body,
      critical: notice.level === "error",
    });
  });

  return {
    name: "Hoard",
    titleView: <div className={staticClasses.Title}>Hoard</div>,
    content: <Content />,
    icon: <FaSave />,
    onDismount() {
      removeEventListener("hoard_notice", listener);
    },
  };
});
