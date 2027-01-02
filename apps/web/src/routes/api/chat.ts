import { createFileRoute } from "@tanstack/react-router";
import { getAgentBaseUrl } from "../../lib/agent.server";

interface ChatRequestBody {
  prompt?: unknown;
}

export const Route = createFileRoute("/api/chat")({
  server: {
    handlers: {
      POST: async ({ request }) => {
        let body: ChatRequestBody;
        try {
          body = (await request.json()) as ChatRequestBody;
        } catch {
          return Response.json({ error: "Invalid JSON request body" }, { status: 400 });
        }

        if (typeof body.prompt !== "string" || body.prompt.trim().length === 0) {
          return Response.json({ error: "prompt must not be empty" }, { status: 400 });
        }

        try {
          const upstream = await fetch(`${getAgentBaseUrl()}/chat`, {
            method: "POST",
            headers: {
              "Content-Type": "application/json",
            },
            body: JSON.stringify({ prompt: body.prompt }),
            signal: request.signal,
          });

          if (!upstream.ok || !upstream.body) {
            const text = await upstream.text().catch(() => "");
            let message = `Agent returned HTTP ${upstream.status}`;
            if (text.trim().length > 0) {
              try {
                const parsed = JSON.parse(text) as { error?: unknown };
                if (typeof parsed.error === "string") {
                  message = parsed.error;
                } else {
                  message = text.trim();
                }
              } catch {
                message = text.trim();
              }
            }
            return Response.json(
              { error: message },
              { status: upstream.status >= 400 ? upstream.status : 502 },
            );
          }

          return new Response(upstream.body, {
            status: 200,
            headers: {
              "Content-Type": "text/event-stream; charset=utf-8",
              "Cache-Control": "no-cache, no-transform",
              Connection: "keep-alive",
            },
          });
        } catch (err) {
          if (err instanceof DOMException && err.name === "AbortError") {
            return new Response(null, { status: 499 });
          }
          const message = err instanceof Error ? err.message : "Failed to reach agent service";
          return Response.json({ error: message }, { status: 502 });
        }
      },
    },
  },
});
