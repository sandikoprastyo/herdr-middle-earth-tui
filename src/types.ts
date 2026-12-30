// Shapes shared between modules. Types only: nothing here runs.
export type Failure = Error & { code?: string; stderr?: string; killed?: boolean; setup?: boolean; offline?: boolean };

export interface Task {
  name: string;
  title?: string;
  url: string;
  list?: { name?: string };
  priority?: { priority: string } | null;
  status: { status: string; type: string; orderindex: number | string };
  due_date?: string | null;
  date_done?: string | null;
  date_closed?: string | null;
  date_updated?: string | null;
}

export interface TaskSource {
  name: string;
  client: { myTasks(): Promise<Task[]>; whoami(): Promise<string> };
}

export interface ForgeItem {
  ref: string;
  title: string;
  url: string;
  state: string;
  labels: string[];
  draft?: boolean;
  project?: string;
}

export interface Waiting {
  kind: string;
  title: string;
  url: string;
  project: string;
}

export interface Forge {
  name: string;
  pull: string;
  check(): Promise<string>;
  pulls(): Promise<ForgeItem[]>;
  issues(state?: string): Promise<ForgeItem[]>;
  createdSince(date: Date): Promise<ForgeItem[]>;
  waiting(): Promise<Waiting[]>;
}

// What `herdr ... list` and `pane layout` answer with.
export interface Agent {
  pane_id: string;
  terminal_id: string;
  workspace_id: string;
  agent: string;
  agent_status: string;
  display_agent?: string;
  tokens?: Record<string, string>;
  terminal_title_stripped?: string;
  cwd?: string;
  // The agent program's own session: it survives a new terminal. Absent for some programs.
  agent_session?: { agent: string; kind: string; value: string } | null;
}

export interface Workspace {
  workspace_id: string;
  label: string;
  tokens?: Record<string, string>;
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Layout {
  tab_id: string;
  workspace_id: string;
  area: Rect;
  panes: { pane_id: string; rect: Rect }[];
  splits: { direction: string; rect: Rect }[];
}

export interface Pane {
  pane_id: string;
  tab_id: string;
  label?: string;
}

// A panel line: `act` runs on click and may answer "moved" when focus left the menu.
export interface Line {
  text: string;
  style?: string;
  act?: () => unknown;
}
