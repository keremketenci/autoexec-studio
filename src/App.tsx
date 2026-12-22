import { AppUpdateBanner, AppUpdateProvider } from "@/components/AppUpdate";
import { SettingsPanel } from "@/components/SettingsPanel";
import { GameDataProvider } from "@/components/game/GameData";
import { SettingsMenu } from "@/components/game/SettingsMenu";
import { StatusBar } from "@/components/game/StatusBar";
import { Welcome } from "@/components/Welcome";
import { useSettings } from "@/settings/SettingsContext";
import { TooltipProvider } from "@/shadcn/ui/tooltip";

export default function App() {
  const { settings } = useSettings();
  return (
    <AppUpdateProvider>
      <GameDataProvider>
        <TooltipProvider>
          {/* Padding keeps content clear of notches, status bars and gesture areas */}
          <div className="flex min-h-dvh flex-col pt-[env(safe-area-inset-top)] pr-[env(safe-area-inset-right)] pb-[env(safe-area-inset-bottom)] pl-[env(safe-area-inset-left)]">
            <header className="flex h-14 items-center justify-between px-4">
              <h1 className="text-lg font-semibold">Autoexec Studio</h1>
              <SettingsPanel />
            </header>
            <AppUpdateBanner />

            {settings.welcomeDone ? (
              <>
                <main className="flex-1 p-4">
                  <SettingsMenu />
                </main>
                <StatusBar />
              </>
            ) : (
              <main className="flex flex-1 items-start justify-center p-4">
                <Welcome />
              </main>
            )}
          </div>
        </TooltipProvider>
      </GameDataProvider>
    </AppUpdateProvider>
  );
}
