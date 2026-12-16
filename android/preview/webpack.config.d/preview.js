if (config.devServer) {
    Object.assign(config.devServer, {
        host: "127.0.0.1",
        port: Number(process.env.NIGHTINGALE_PREVIEW_PORT || 8090),
        allowedHosts: ["127.0.0.1", "localhost"],
        open: process.env.NIGHTINGALE_PREVIEW_OPEN !== "0",
        // The default also exposes the project root. Only serve assembled web resources.
        static: {
            directory: require("path").resolve(__dirname, "../../../processedResources/wasmJs/main"),
            serveIndex: false,
        },
        hot: false,
        liveReload: true,
    });
}
