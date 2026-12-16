/**
 * Whether the Settings dialog is open, and on which section: shared, so
 * something other than the Settings button can open it where it is needed
 * (a composition tab's problem mark opens Problems).
 */
export type SettingsSection = 'appearance' | 'agents' | 'performance' | 'workspace' | 'developer' | 'problems' | 'log';

export const settingsDialog: { open: boolean; section: SettingsSection } = $state({ open: false, section: 'appearance' });

export function openSettings(section?: SettingsSection) {
  if (section) settingsDialog.section = section;
  settingsDialog.open = true;
}
