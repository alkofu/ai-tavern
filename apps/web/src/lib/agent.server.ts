const DEFAULT_AGENT_URL = "http://127.0.0.1:3000";

export function getAgentBaseUrl(): string {
  const raw = process.env.AGENT_URL?.trim();
  const base = raw && raw.length > 0 ? raw : DEFAULT_AGENT_URL;
  return base.replace(/\/+$/, "");
}
