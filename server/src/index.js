import { handle } from "./app.js";
import { maintain } from "./store.js";

export default {
  fetch: (request, env) => handle(request, env, Date.now()),
  scheduled: async (controller, env) => {
    await maintain(env.DB, controller.scheduledTime);
  },
};
