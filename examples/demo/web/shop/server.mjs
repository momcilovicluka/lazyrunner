// The demo shop's dev server: serves a page on the port it's given, and plays a shopper - every moment it calls the
// Orders, Billing and Pricing APIs, through node:http so the stack map draws the calls, and works out what to offer next (the
// profile's hot spot). It needs no packages to run: ESLint is for the Lint view.
import { createServer, request } from "node:http";
import { connect } from "node:net";
import { recommend } from "./src/recommend.js";

const port = Number(process.argv[2] ?? 47311);
const ORDERS = "http://localhost:47211";
const BILLING = "http://localhost:47212";
const PRICING = "http://localhost:47213";
const VISITS = [
  ["GET", `${ORDERS}/api/orders?page=1`],
  ["GET", `${ORDERS}/api/orders/1004`],
  ["GET", `${PRICING}/api/quotes/MUG-01?quantity=2`],
  ["GET", `${BILLING}/api/invoices/12`],
  ["GET", `${ORDERS}/api/orders?page=2`],
  ["POST", `${ORDERS}/api/orders`],
  ["GET", `${BILLING}/api/invoices/14`],
  ["GET", `${PRICING}/api/prices`],
  ["GET", `${ORDERS}/api/orders/1017`],
  ["GET", `${ORDERS}/api/orders/report`],
  ["GET", `${PRICING}/api/quotes/VASE-09`],
  ["GET", `${BILLING}/api/invoices/9`],
  ["GET", `${ORDERS}/api/orders/1099`],
];

const call = (method, url) =>
  new Promise((done, failed) => {
    const sent = request(url, { method }, (response) => {
      response.resume();
      done(response.statusCode);
    });
    sent.on("error", failed);
    sent.end();
  });

// Whether an API listens yet, so the calls start once it does.
const listens = (url) =>
  new Promise((done) => {
    const socket = connect(new URL(url).port, "localhost");
    socket.once("connect", () => socket.end(() => done(true)));
    socket.once("error", () => done(false));
  });

createServer((_, response) => {
  response.setHeader("content-type", "text/html");
  response.end("<h1>Demo shop</h1>");
}).listen(port, () => {
  console.log("demo shop dev server");
  console.log(`  ➜  Local:   http://localhost:${port}/`);
});

let next = 0;
setInterval(async () => {
  const [method, url] = VISITS[next % VISITS.length];
  if (!(await listens(url))) return;
  next += 1;
  recommend([next, next * 3, next * 7]);
  try {
    const status = await call(method, url);
    console.log(`shopper: ${method} ${new URL(url).pathname} → ${status}`);
  } catch {
    // The API stopped meanwhile.
  }
}, 900);
