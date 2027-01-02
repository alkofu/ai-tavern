export interface TokenPayload {
  content: string;
}

export interface ErrorPayload {
  error: string;
  causes?: string[];
}

export class AgentStreamError extends Error {
  readonly causes: string[];

  constructor(payload: ErrorPayload) {
    const suffix =
      payload.causes && payload.causes.length > 0 ? ` (${payload.causes.join("; ")})` : "";
    super(`${payload.error}${suffix}`);
    this.name = "AgentStreamError";
    this.causes = payload.causes ?? [];
  }
}

export class SseParser {
  private event: string | null = null;
  private data: string[] = [];

  processLine(rawLine: string, onToken: (token: string) => void): boolean {
    const line = rawLine.endsWith("\r") ? rawLine.slice(0, -1) : rawLine;
    if (line === "") {
      return this.dispatch(onToken);
    }
    if (line.startsWith(":")) {
      return false;
    }

    const colonIndex = line.indexOf(":");
    const field = colonIndex === -1 ? line : line.slice(0, colonIndex);
    let value = colonIndex === -1 ? "" : line.slice(colonIndex + 1);
    if (value.startsWith(" ")) {
      value = value.slice(1);
    }

    if (field === "event") {
      this.event = value;
    } else if (field === "data") {
      this.data.push(value);
    }

    return false;
  }

  dispatch(onToken: (token: string) => void): boolean {
    if (this.event === null && this.data.length === 0) {
      return false;
    }

    const eventName = this.event ?? "message";
    const data = this.data.join("\n");
    this.event = null;
    this.data = [];

    if (eventName === "token") {
      const payload = JSON.parse(data) as TokenPayload;
      onToken(payload.content);
      return false;
    }

    if (eventName === "done") {
      return true;
    }

    if (eventName === "error") {
      const payload = JSON.parse(data) as ErrorPayload;
      throw new AgentStreamError(payload);
    }

    return false;
  }
}

export async function readChatSseStream(
  body: ReadableStream<Uint8Array>,
  onToken: (token: string) => void,
): Promise<void> {
  const reader = body.getReader();
  const decoder = new TextDecoder();
  const parser = new SseParser();
  let buffer = "";

  try {
    while (true) {
      const { value, done } = await reader.read();
      if (done) {
        break;
      }

      buffer += decoder.decode(value, { stream: true });

      let newlineIndex = buffer.indexOf("\n");
      while (newlineIndex !== -1) {
        const line = buffer.slice(0, newlineIndex);
        buffer = buffer.slice(newlineIndex + 1);

        if (parser.processLine(line, onToken)) {
          return;
        }
        newlineIndex = buffer.indexOf("\n");
      }
    }

    buffer += decoder.decode();
    if (buffer.length > 0 && parser.processLine(buffer, onToken)) {
      return;
    }
    if (parser.dispatch(onToken)) {
      return;
    }

    throw new Error("Chat SSE stream ended before completion");
  } finally {
    reader.releaseLock();
  }
}
