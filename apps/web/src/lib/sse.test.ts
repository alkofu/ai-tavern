import { describe, expect, it } from "vite-plus/test";
import { AgentStreamError, SseParser, readChatSseStream } from "./sse";

function streamFromChunks(chunks: string[]): ReadableStream<Uint8Array> {
  const encoder = new TextEncoder();
  return new ReadableStream({
    start(controller) {
      for (const chunk of chunks) {
        controller.enqueue(encoder.encode(chunk));
      }
      controller.close();
    },
  });
}

describe("SseParser", () => {
  it("streams tokens until done", () => {
    const parser = new SseParser();
    const tokens: string[] = [];

    const lines = [
      ": keep-alive",
      "event: token\r",
      'data: {"content":"Hel"}\r',
      "\r",
      "event: token",
      'data: {"content":"lo!"}',
      "",
      "event: done",
      "data: {}",
      "",
    ];

    let done = false;
    for (const line of lines) {
      if (parser.processLine(line, (tok) => tokens.push(tok))) {
        done = true;
        break;
      }
    }

    expect(done).toBe(true);
    expect(tokens).toEqual(["Hel", "lo!"]);
  });

  it("throws AgentStreamError with causes on error event", () => {
    const parser = new SseParser();

    expect(parser.processLine("event: error", () => {})).toBe(false);
    expect(
      parser.processLine(
        'data: {"error":"request failed","causes":["connection refused"]}',
        () => {},
      ),
    ).toBe(false);

    expect(() => parser.processLine("", () => {})).toThrowError(AgentStreamError);
  });

  it("ignores unknown events", () => {
    const parser = new SseParser();
    for (const line of ["event: ping", "data: {}", ""]) {
      expect(parser.processLine(line, () => {})).toBe(false);
    }
  });
});

describe("readChatSseStream", () => {
  it("handles split chunks across SSE frames", async () => {
    const tokens: string[] = [];
    const stream = streamFromChunks([
      'event: token\ndata: {"content":"Hi',
      ' there"}\n\nevent: do',
      "ne\ndata: {}\n\n",
    ]);

    await readChatSseStream(stream, (tok) => tokens.push(tok));
    expect(tokens).toEqual(["Hi there"]);
  });

  it("rejects streams that end before done", async () => {
    const stream = streamFromChunks(['event: token\ndata: {"content":"Hi"}\n\n']);

    await expect(readChatSseStream(stream, () => {})).rejects.toThrow(
      "Chat SSE stream ended before completion",
    );
  });
});
