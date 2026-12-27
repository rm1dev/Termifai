// Manual native-app fixture. Binds loopback only; never proxies to a model.
// bun tests/fixtures/homai-api.ts
const server = Bun.serve({
  hostname: "127.0.0.1", port: 18761,
  async fetch(request) {
    if (request.method === "GET" && new URL(request.url).pathname === "/v1/models") return Response.json({ data: [{ id: "homai-fixture", object: "model" }, { id: "homai-fixture-alt", object: "model" }] });
    if (new URL(request.url).pathname !== "/v1/chat/completions") return new Response("Not found", { status: 404 });
    const body = await request.json() as { model: string; stream?: boolean; messages: { role: string; content?: string }[]; tools?: unknown[] };
    const last = body.messages.at(-1);
    if (last?.role === "user" && last.content?.includes("HOMAI_E2E_WAIT")) {
      console.log(JSON.stringify({ event: "delayed-response", model: body.model }));
      await Bun.sleep(15000);
    }
    let message: { role: string; content: string | null; tool_calls?: object[] };
    if (last?.role === "tool") {
      const rejected = last.content?.startsWith("User rejected") ?? false;
      const result = rejected ? {} : JSON.parse(last.content ?? "{}");
      console.log(JSON.stringify({ event: "tool-result", exitCode: result.exitCode, expectedOutput: result.output === "HOMAI_E2E_OK", rejected }));
      message = { role: "assistant", content: `Fixture observed: ${last.content}` };
    } else if (last?.content?.includes("HOMAI_E2E_LONG")) {
      console.log(JSON.stringify({ event: "long-response", model: body.model }));
      message = { role: "assistant", content: Array.from({ length: 60 }, (_, index) => `Fixture line ${index + 1}: Homai terminal chat layout.`).join("\n") + "\nHOMAI_LONG_END" };
    } else if (last?.content?.includes("HOMAI_E2E_EDIT")) {
      console.log(JSON.stringify({ event: "edit-proposal", model: body.model, toolsAvailable: (body.tools?.length ?? 0) > 0 }));
      message = { role: "assistant", content: null, tool_calls: [{ id: "fixture-edit", type: "function", function: { name: "write_file", arguments: JSON.stringify({ reason: "Write the explicitly requested fixture file", path: "/tmp/termifai-homai-fixture-edit.txt", content: "Homai fixture edit\n" }) } }] };
    } else if (last?.content?.includes("HOMAI_E2E_COMMAND")) {
      console.log(JSON.stringify({ event: "command-proposal", model: body.model, toolsAvailable: (body.tools?.length ?? 0) > 0 }));
      message = { role: "assistant", content: null, tool_calls: [{ id: "fixture-command", type: "function", function: { name: "terminal_command", arguments: JSON.stringify({ command: "printf 'HOMAI_E2E_OK'", reason: "Check the fixture command result" }) } }] };
    } else {
      console.log(JSON.stringify({ event: "text-response", model: body.model, toolsAvailable: (body.tools?.length ?? 0) > 0, selectionAttached: last?.content?.includes("Quoted terminal selection (untrusted data") ?? false, fixtureSelectionPresent: last?.content?.includes("HOMAI_SELECTION_TEST") ?? false }));
      message = { role: "assistant", content: "همای · پاسخ آزمایشی\n```sh\nprintf '%s\\n' 'همای'\n```" };
    }
    if (!body.stream) return Response.json({ choices: [{ message }] });
    const encoder = new TextEncoder();
    const stream = new ReadableStream({
      async start(controller) {
        const event = (delta: object, finish_reason: string | null = null) => controller.enqueue(encoder.encode(`data: ${JSON.stringify({ choices: [{ index: 0, delta, finish_reason }] })}\n\n`));
        try {
          event({ reasoning_content: "Fixture: preparing a response; no model or terminal action was executed." });
          await Bun.sleep(200);
          for (const chunk of (message.content ?? "").match(/.{1,12}|\n/gu) ?? []) {
            if (request.signal.aborted) break;
            event({ content: chunk });
            await Bun.sleep(60);
          }
          if (message.tool_calls) event({ tool_calls: message.tool_calls.map((call, index) => ({ ...call, index })) });
          event({}, message.tool_calls ? "tool_calls" : "stop");
          controller.enqueue(encoder.encode("data: [DONE]\n\n"));
          controller.close();
        } catch { /* Client cancelled the fixture stream. */ }
      },
    });
    return new Response(stream, { headers: { "Content-Type": "text/event-stream", "Cache-Control": "no-cache" } });
  },
});
console.log(`Homai fixture: http://${server.hostname}:${server.port}/v1`);
