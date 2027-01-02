import { login } from "./login.js";

const start = async () => {
  const { config } = await import("./env.js");

  if (config.mode === "stdio") {
    const { StdioServerTransport } =
      await import("@modelcontextprotocol/sdk/server/stdio.js");
    const { stdioTools } = await import("./server.js");
    const { graphql } = await import("./graphql.js");
    const server = await stdioTools({
      request: graphql(config.apiUrl, config.token, true),
      writable: true,
    });
    await server.connect(new StdioServerTransport());
  } else {
    const { serve } = await import("@hono/node-server");
    const { createHttpService } = await import("./http.js");
    const service = await createHttpService(config);
    serve({
      fetch: service.fetch,
      hostname: config.listenHost,
      port: config.port,
    });
  }
};

if (process.argv[2] === "login") {
  try {
    await login(process.argv.slice(3));
  } catch (error) {
    process.stderr.write(
      error instanceof Error ? `${error.message}\n` : "Sign-in failed.\n"
    );
    process.exitCode = 1;
  }
} else {
  await start();
}
