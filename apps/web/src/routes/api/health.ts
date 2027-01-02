import { createFileRoute } from "@tanstack/react-router";
import { getAgentBaseUrl } from "../../lib/agent.server";

export const Route = createFileRoute("/api/health")({
  server: {
    handlers: {
      GET: async () => {
        const agentUrl = getAgentBaseUrl();
        try {
          const response = await fetch(`${agentUrl}/health`, {
            signal: AbortSignal.timeout(3000),
          });
          if (!response.ok) {
            return Response.json(
              {
                web: "ok",
                agent: {
                  reachable: false,
                  error: `Agent returned HTTP ${response.status}`,
                },
              },
              { status: 502 },
            );
          }
          const payload = (await response.json()) as Record<string, unknown>;
          return Response.json({
            web: "ok",
            agent: {
              reachable: true,
              ...payload,
            },
          });
        } catch (err) {
          return Response.json(
            {
              web: "ok",
              agent: {
                reachable: false,
                error: err instanceof Error ? err.message : "Agent is unreachable",
              },
            },
            { status: 503 },
          );
        }
      },
    },
  },
});
