import type { Command } from './Slash'

export const catalog = [
  ['files', 'Create, edit, move or trash local files', 'file'],
  ['permissions', 'Manage local file access', 'settings'],
  ['codex', 'Browse local Codex chats', 'chat'],
  ['resume', 'Resume a saved chat in the island', 'chat'],
  ['usage', 'Chat activity and reported tokens', 'pulse'],
  ['export', 'Save chat as Markdown · optional filename', 'file'],
  ['limits', 'Check Codex limits and reset times', 'clock'],
  ['help', 'Browse all commands', 'prompt'],
  ['model', 'Choose a chat model', 'layers'],
  ['attach', 'Attach text files', 'clip'],
  ['detach', 'Remove pending attachments', 'close'],
  ['new', 'Start a new chat', 'compose'],
  ['search', 'Search conversations · optional text', 'search'],
  ['rename', 'Rename this chat · optional title', 'edit'],
  ['pin', 'Pin or unpin this chat', 'pin'],
  ['archive', 'Archive or restore this chat', 'chat'],
  ['copy', 'Copy the last reply', 'copy'],
  ['warp', 'Cloudflare WARP settings and IP rotation', 'globe'],
  ['customize', 'Show, hide or reorder sidebar items', 'sliders'],
  ['context', 'Toggle project context', 'context'],
  ['sidebar', 'Toggle the sidebar', 'panel'],
  ['instructions', 'Inspect active instructions'],
  ['projects', 'Manage projects', 'folder'],
  ['open', 'Import a project folder', 'folder'],
  ['docs', 'Open Markdown documents', 'file'],
  ['prompts', 'Manage system prompts'],
  ['skills', 'Manage skills', 'skill'],
  ['jailbreaks', 'Assign jailbreak prompts to models', 'unlock'],
  ['extensions', 'Manage extensions', 'extension'],
  ['accounts', 'Connect providers', 'settings'],
  ['settings', 'Open settings', 'settings'],
  ['shortcuts', 'Show keyboard shortcuts'],
  ['theme', 'Choose light, dark or system', 'contrast'],
  ['snow', 'Toggle snowfall', 'skill'],
  ['stop', 'Stop the active operation', 'stop'],
  ['palette', 'Open the command palette', 'search'],
] as const
export type CommandName = typeof catalog[number][0]
export function bindCommands(actions: Record<CommandName, Command[2]>): Command[] {
  return catalog.map(([name, label, icon]) => [name, label, actions[name], icon])
}
