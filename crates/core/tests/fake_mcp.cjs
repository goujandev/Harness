// A tiny stdio MCP server for tests, with tools that misbehave on purpose.
const send = (m) => process.stdout.write(JSON.stringify({ jsonrpc: '2.0', ...m }) + '\n');
const text = (id, t, isError) => send({ id, result: { content: [{ type: 'text', text: t }], isError } });
const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
if (process.argv[2] === 'broken') { console.error('no config found'); process.exit(3); }
if (process.argv[2] === 'mute') setInterval(() => {}, 1000);
else require('readline').createInterface({ input: process.stdin }).on('line', (l) => {
  const { id, method, params } = JSON.parse(l);
  if (method === 'initialize') send({ id, result: { protocolVersion: params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name: 'fake', version: '1' } } });
  else if (method === 'tools/list') send({ id, result: { tools: ['slow', 'crash', 'echo', 'env', 'big', 'image', 'fail'].map((name) => ({ name, description: name, inputSchema: { type: 'object' } })) } });
  else if (method === 'tools/call') ({
    echo: () => text(id, `you said ${params.arguments.say}`), env: () => text(id, `token=${process.env.TOKEN} arg=${process.argv[3]}`), fail: () => text(id, 'bad input', true),
    slow: () => {}, crash: () => setTimeout(() => process.exit(1), 150), big: () => text(id, 'line\n'.repeat(20000)), image: () => send({ id, result: { content: [{ type: 'image', data: png, mimeType: 'image/png' }] } }),
  })[params.name]();
  else if (id !== undefined) send({ id, result: {} });
}).on('close', () => process.exit(0));
