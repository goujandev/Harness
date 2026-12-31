// Test-only subprocess. No network or provider libraries.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const args = process.argv.slice(2);
const emit = value => console.log(JSON.stringify(value));
const arg = name => args[args.indexOf(name) + 1];
const has = name => assert.ok(args.includes(name), name);

assert.equal(process.cwd(), path.dirname(__filename));
assert.equal(process.env.OPENAI_API_KEY, undefined);
assert.equal(process.env.ANTHROPIC_API_KEY, undefined);
assert.equal(process.env.CLAUDE_CODE_OAUTH_TOKEN, undefined);
assert.equal(process.env.ANTHROPIC_BASE_URL, undefined);

const badAuth = fs.existsSync("api-key-only");
if (args[0] === "login") {
  assert.deepEqual(args, ["login", "status"]);
  console.error(badAuth ? "Logged in using an API key" : "Logged in using ChatGPT");
} else if (args.includes("auth")) {
  has("--restricted");
  has("--safe-mode");
  emit({ loggedIn: true, authMethod: badAuth ? "api_key" : "claude.ai", apiProvider: "firstParty" });
} else if (args[0] === "app-server") {
  assert.equal(arg("--listen"), "stdio://");
  const rl = require("node:readline").createInterface({ input: process.stdin });
  rl.on("line", line => {
    const { id, method, params } = JSON.parse(line);
    if (method === "initialized") return;
    let result;
    switch (method) {
      case "initialize":
        assert.equal(params.clientInfo.name, "alloy");
        if (args.includes("image_generation")) assert.equal(params.capabilities.experimentalApi,true);
        result = { userAgent: "test" };
        break;
      case "account/read":
        assert.equal(params.refreshToken, false);
        result = { account: { type: badAuth ? "apiKey" : "chatgpt" } };
        break;
      case "model/list":
        assert.equal(params.includeHidden, false);
        result = params.cursor
          ? { data: [{ id: "two" }], nextCursor: null }
          : { data: [{ id: "one" }], nextCursor: "next" };
        break;
      case "account/rateLimits/read":
        result = { rateLimits: { primary: { windowDurationMins: 300, usedPercent: 29, resetsAt: 4070908800 } } };
        break;
      case "modelProvider/capabilities/read":
        assert.equal(args[args.indexOf("image_generation") - 1], "--enable");
        for (const f of ["shell_tool","unified_exec","hooks","plugins","view_image","browser_use","computer_use","multi_agent"]) {
          assert.equal(args[args.indexOf(f) - 1], "--disable");
        }
        result = {imageGeneration: !fs.existsSync("unavailable"), webSearch:false};
        break;
      case "config/read":
        result = {config:{mcp_servers:{example:{enabled:true}}}};
        break;
      case "thread/start":
        assert.equal(params.cwd, process.cwd());
        assert.equal(params.model,"remote");
        assert.equal(params.ephemeral,true);
        assert.equal(params.experimentalRawEvents,true);
        assert.equal(params.allowProviderModelFallback,false);
        assert.equal(params.approvalPolicy,"never");
        assert.equal(params.sandbox,"read-only");
        assert.equal(params.config.mcp_servers.example.enabled,false);
        result = {thread:{id:"a1-b2"},modelProvider:"openai",approvalPolicy:"never",sandbox:{type:"readOnly",networkAccess:false}};
        break;
      case "turn/start": {
        assert.equal(params.threadId,"a1-b2");
        assert.equal(params.input[0].text,"Draw a pixel.");
        const key = {threadId:"a1-b2",turnId:"turn-1"};
        emit({id,result:{turn:{id:key.turnId}}});
        if (fs.existsSync("unsafe")) {
          emit({method:"item/started",params:{...key,item:{type:"commandExecution"}}});
        }
        const pixel = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        const raw = fs.existsSync("raw-only") || fs.existsSync("both");
        if (raw) {
          emit({method:"rawResponseItem/completed",params:{...key,item:{type:"reasoning",result:"ignore me"}}});
          emit({method:"rawResponseItem/completed",params:{...key,item:{type:"image_generation_call",status:"completed",result:pixel}}});
        }
        if (!raw || fs.existsSync("both")) {
          emit({method:"item/completed",params:{...key,item:{type:"imageGeneration",status:"completed",result:pixel}}});
        }
        emit({method:"thread/tokenUsage/updated",params:{...key,tokenUsage:{total:{inputTokens:81,outputTokens:20}}}});
        emit({method:"turn/completed",params:{threadId:key.threadId,turn:{id:key.turnId,status:"completed"}}});
        return;
      }
      default:
        throw new Error("Unapproved RPC");
    }
    emit({ id, result });
  });
} else {
  assert.ok(!badAuth);
  const input = fs.readFileSync(0, "utf8");
  assert.ok(!input.includes("PRIVATE REASONING"));
  const review = input.includes("ALLOY_REVIEW_FIXTURE");
  const answer = review
    ? { content: JSON.stringify({ decision: "approve", reason: "Routine requested change." }), calls: [] }
    : { content: "Checking the file", calls: [{ name: "read_file", arguments: '{"path":"a.txt"}' }] };
  if (args[0] === "exec") {
    assert.equal(arg("--model"), "remote");
    assert.equal(arg("--sandbox"), "read-only");
    has("--ignore-user-config");
    has("--ephemeral");
    has("--json");
    has('model_provider="openai"');
    has('forced_login_method="chatgpt"');
    has('model_reasoning_effort="high"');
    for (const f of ["shell_tool", "unified_exec", "plugins", "hooks", "apps", "view_image", "browser_use", "multi_agent", "goals"]) {
      assert.equal(args[args.indexOf(f) - 1], "--disable");
    }
    assert.equal(JSON.parse(fs.readFileSync(arg("--output-schema"))).additionalProperties, false);
    if (review) {
      assert.ok(!args.includes("--image"));
      assert.ok(input.includes('"tools":[]'));
    } else {
      assert.equal(fs.readFileSync(arg("--image"), "utf8"), "fake image");
      assert.ok(input.includes("[Attached image 1]"));
    }
    assert.ok(!input.includes("base64"));
    if (fs.existsSync("hang")) {
      fs.writeFileSync("started", "1");
      setInterval(() => {}, 60000);
    }
    emit({ type: "item.completed", item: { type: "error", message: "Warning about model metadata" } });
    emit({ type: "item.completed", item: { type: "reasoning", text: "PRIVATE REASONING" } });
    emit({ type: "item.completed", item: { type: "agent_message", text: JSON.stringify(answer) } });
    emit({ type: "turn.completed", usage: { input_tokens: 120, cached_input_tokens: 50, output_tokens: 20 } });
  } else {
    has("--print");
    has("--restricted");
    has("--safe-mode");
    has("--strict-mcp-config");
    has("--disable-slash-commands");
    has("--no-session-persistence");
    assert.equal(arg("--permission-mode"), "dontAsk");
    assert.equal(arg("--tools"), "");
    assert.equal(arg("--input-format"), "stream-json");
    assert.equal(arg("--output-format"), "stream-json");
    const request = JSON.parse(input);
    if (request.type === "control_request") {
      assert.equal(request.request.subtype, "initialize");
      emit({ type: "control_response", response: { request_id: request.request_id, response: {
        models: [{ value: "sonnet", resolvedModel: "test-id", supportedEffortLevels: ["low", "medium", "high"] }]
      } } });
    } else {
      assert.equal(arg("--model"), "remote");
      assert.equal(arg("--effort"), "high");
      assert.equal(JSON.parse(arg("--json-schema")).additionalProperties, false);
      assert.equal(request.type, "user");
      if (review) {
        assert.equal(request.message.content.length, 1);
        assert.ok(request.message.content[0].text.includes('"tools":[]'));
      } else {
        assert.equal(request.message.content[1].source.data, "ZmFrZSBpbWFnZQ==");
      }
      emit({ type: "system", subtype: "init", apiKeySource: "none" });
      emit({ type: "assistant", message: { content: [{ type: "thinking", thinking: "PRIVATE REASONING" }],
        usage: { input_tokens: 40, output_tokens: 2, cache_read_input_tokens: 5 } } });
      emit({ type: "rate_limit_event", rate_limit_info: { rateLimitType: "five_hour", utilization: 0.25, resetsAt: Math.floor(Date.now()/1000) + 3600 } });
      emit({ type: "result", subtype: "success", total_cost_usd: 1000, structured_output: answer,
        usage: { input_tokens: 50, cache_read_input_tokens: 50, cache_creation_input_tokens: 20, output_tokens: 20 },
        modelUsage: { remote: { contextWindow: 200000 } } });
    }
  }
}
