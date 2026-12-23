declare module '*.wasm' {
  const module: WebAssembly.Module;
  export default module;
}
declare module '*assets.js' {
  const files: Record<string, [string, string]>;
  export default files;
}

declare module '*.graphql' { const query:string; export default query; }
