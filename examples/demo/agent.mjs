// Plays an agent for the recording docs/demo/agent.tape: a client of `lazyrunner mcp`, as Claude Code is one, that looks
// into what fails in the shop open in lazyrunner while you watch. Run it in this folder: node agent.mjs [seconds]. It
// starts that long after the shop's apps listen.
import { spawn } from "node:child_process";
import { connect } from "node:net";
import { createInterface } from "node:readline";
import { setTimeout as sleep } from "node:timers/promises";

const FIRST_LOOK = Number(process.argv[2] ?? 0) * 1000;
const READING = 3500;
// It asks again when lazyrunner is doing something else.
const BUSY = 1000;
const PORTS = [47211, 47212, 47213, 47311];

const listens = (port) =>
  new Promise((done) => {
    const socket = connect(port, "localhost");
    socket.once("connect", () => socket.end(() => done(true)));
    socket.once("error", () => done(false));
  });
for (const port of PORTS) while (!(await listens(port))) await sleep(500);
await sleep(FIRST_LOOK);

const server = spawn("lazyrunner", ["mcp"], { stdio: ["pipe", "pipe", "ignore"] });
const waiting = new Map();
let last = 0;

createInterface({ input: server.stdout }).on("line", (line) => {
  const { id, result, error } = JSON.parse(line);
  waiting.get(id)?.({ result, error });
  waiting.delete(id);
});

const send = (message) => server.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
const ask = (method, params) =>
  new Promise((done) => {
    last += 1;
    waiting.set(last, done);
    send({ id: last, method, params });
  });

// A tool's answer, as the object its text holds.
const call = async (name, args = {}) => {
  const { result, error } = await ask("tools/call", { name, arguments: args });
  const text = result?.content?.[0]?.text ?? "";
  if (result?.isError && text.startsWith("busy")) {
    await sleep(BUSY);
    return call(name, args);
  }
  if (error || result.isError) console.error(`${name}: ${error?.message ?? text}`);
  try {
    return JSON.parse(text);
  } catch {
    return {};
  }
};
const look = async (name, args) => {
  const answer = await call(name, args);
  await sleep(READING);
  return answer;
};

await ask("initialize", {
  protocolVersion: "2025-06-18",
  capabilities: {},
  clientInfo: { name: "demo-agent", version: "1" },
});
send({ method: "notifications/initialized" });

const status = await look("get_status");
if (!status.apps?.length) {
  console.error("lazyrunner isn't open on this folder");
  process.exit(1);
}

// What failed: the requests, one of Billing's with what it logged, then Pricing's exception among the events.
const failed = await look("get_requests", { errors_only: true });
const invoice = failed.requests?.find((request) => request.app === "billing");
if (invoice) await look("get_request", { id: invoice.id });
await look("get_events", { level: "Warning" });
await look("get_errors", { app: "pricing" });

// What the code says: Orders' tests, then the migration the database waits for.
await call("run_tests", { suite: "Orders.Tests" });
await call("wait", { for: "tests_done", timeout_sec: 120 });
await look("get_test_results", { suite: "Orders.Tests" });
await call("check_migrations", {});
await call("wait", { for: "migrations_checked", timeout_sec: 60 });
await look("get_migrations");

// And whether an endpoint holds up.
const served = await call("get_requests", { app: "orders", path: "/api/orders/1004" });
if (served.requests?.length) await look("burst", { id: served.requests[0].id });
await look("get_stack");
server.stdin.end();
