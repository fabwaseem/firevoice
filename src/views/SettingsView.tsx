import { PageHeader } from "@/components/shell/PageHeader";
import { AppearanceSection, RenderingSection } from "@/components/settings/PreferencesSections";
import { AboutSection, DataSection } from "@/components/settings/DataAboutSections";
import { PathsSection } from "@/components/settings/PathsSection";
import { ConnectSection } from "@/components/settings/ConnectSection";
import { ApiSection } from "@/components/settings/ApiSection";
import { StartupSection } from "@/components/settings/StartupSection";
import { PrivacySection } from "@/components/settings/PrivacySection";
import { SystemSection } from "@/components/settings/SystemSection";

export function SettingsView() {
  return (
    <div className="page-width fade-up">
      <PageHeader title="Settings" subtitle="How FireVoice looks, starts and renders, what it may use of this computer, and where it keeps your files." />
      {/* a preferences list: each section's name on the left, its controls on the right (globals.css, .settings-list) */}
      <div className="settings-list flex flex-col gap-4">
        <AppearanceSection />
        <StartupSection />
        <PrivacySection />
        <RenderingSection />
        <SystemSection />
        <DataSection />
        <PathsSection />
        <ConnectSection />
        <ApiSection />
        <AboutSection />
      </div>
    </div>
  );
}
