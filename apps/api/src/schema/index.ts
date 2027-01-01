import { builder } from "./builder";
import "./types.js";
import "./queries.js";
import "./mutations.js";
import "./mcp-sign-in.js";
import "./account-deletion.js";
import "./demo-sign-in.js";
import "./household-types.js";
import "./household-queries.js";
import "./household-changes.js";
import "./timer-push.js";
import "./household-mutations.js";
import "./event-range-queries.js";
import "./measurement-types.js";
import "./measurement-mutations.js";

export const schema = builder.toSchema();
