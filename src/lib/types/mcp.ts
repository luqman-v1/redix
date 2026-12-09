export interface McpSession {
  pid: number;
  client: string;
  version: string;
  startedAt: number;
  lastSeen: number;
  toolCalls: number;
  lastTool: string | null;
}

export interface McpStatus {
  enabled: boolean;
  sessions: McpSession[];
  /** This executable, the path an agent config has to point at. */
  command: string;
}
