// Pmd VS Code extension: language support for .pds/.pd, a minimal
// LSP client for `pmd lsp` (diagnostics, formatting, completion,
// hover, definition — exactly what the server implements), check /
// run commands, and an MCP server definition provider so VS Code
// agent mode can use `pmd mcp` (22 tools). No npm dependencies:
// the LSP wire protocol (Content-Length-framed JSON-RPC) is small
// enough to speak directly, mirroring the server's own approach.
"use strict";

const vscode = require("vscode");
const { spawn } = require("child_process");

let client = null;
let diagnostics = null;
let output = null;

function pmdPath() {
  return vscode.workspace.getConfiguration("pmd").get("path") || "pmd";
}

class LspClient {
  constructor(command) {
    this.proc = spawn(command, ["lsp"], { stdio: ["pipe", "pipe", "pipe"] });
    this.buffer = Buffer.alloc(0);
    this.nextId = 1;
    this.pending = new Map();
    this.openDocs = new Map(); // uri -> version
    this.ready = false;
    this.proc.stdout.on("data", (chunk) => this.onData(chunk));
    this.proc.stderr.on("data", (chunk) => {
      if (output) output.append(chunk.toString());
    });
    this.proc.on("error", (err) => {
      vscode.window.showErrorMessage(
        `Pmd: cannot start "${command} lsp" (${err.message}). ` +
          "Install Pmd (https://pmdlang.com/install/) or set pmd.path."
      );
    });
    this.proc.on("exit", () => {
      for (const { reject } of this.pending.values()) {
        reject(new Error("pmd lsp exited"));
      }
      this.pending.clear();
      this.ready = false;
    });
  }

  onData(chunk) {
    this.buffer = Buffer.concat([this.buffer, chunk]);
    for (;;) {
      const headerEnd = this.buffer.indexOf("\r\n\r\n");
      if (headerEnd === -1) return;
      const header = this.buffer.slice(0, headerEnd).toString("ascii");
      const match = /Content-Length:\s*(\d+)/i.exec(header);
      if (!match) {
        this.buffer = this.buffer.slice(headerEnd + 4);
        continue;
      }
      const length = parseInt(match[1], 10);
      const start = headerEnd + 4;
      if (this.buffer.length < start + length) return;
      const body = this.buffer.slice(start, start + length).toString("utf8");
      this.buffer = this.buffer.slice(start + length);
      let msg;
      try {
        msg = JSON.parse(body);
      } catch {
        continue;
      }
      this.onMessage(msg);
    }
  }

  onMessage(msg) {
    if (msg.id !== undefined && this.pending.has(msg.id)) {
      const { resolve, reject } = this.pending.get(msg.id);
      this.pending.delete(msg.id);
      if (msg.error) reject(new Error(msg.error.message || "LSP error"));
      else resolve(msg.result);
      return;
    }
    if (msg.method === "textDocument/publishDiagnostics" && msg.params) {
      const uri = vscode.Uri.parse(msg.params.uri);
      const items = (msg.params.diagnostics || []).map((d) => {
        const range = new vscode.Range(
          d.range.start.line,
          d.range.start.character,
          d.range.end.line,
          d.range.end.character
        );
        const severity =
          d.severity === 2
            ? vscode.DiagnosticSeverity.Warning
            : d.severity === 3
              ? vscode.DiagnosticSeverity.Information
              : d.severity === 4
                ? vscode.DiagnosticSeverity.Hint
                : vscode.DiagnosticSeverity.Error;
        const diag = new vscode.Diagnostic(range, d.message, severity);
        diag.source = d.source || "pmd";
        return diag;
      });
      diagnostics.set(uri, items);
    }
  }

  send(msg) {
    const body = JSON.stringify(msg);
    this.proc.stdin.write(
      `Content-Length: ${Buffer.byteLength(body, "utf8")}\r\n\r\n${body}`
    );
  }

  request(method, params) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.send({ jsonrpc: "2.0", id, method, params });
    });
  }

  notify(method, params) {
    this.send({ jsonrpc: "2.0", method, params });
  }

  async start() {
    const folders = vscode.workspace.workspaceFolders || [];
    await this.request("initialize", {
      processId: process.pid,
      rootUri: folders.length ? folders[0].uri.toString() : null,
      capabilities: {},
      workspaceFolders: folders.map((f) => ({
        uri: f.uri.toString(),
        name: f.name,
      })),
    });
    this.notify("initialized", {});
    this.ready = true;
    for (const doc of vscode.workspace.textDocuments) this.didOpen(doc);
  }

  isPmd(doc) {
    return doc && doc.languageId === "pmd" && doc.uri.scheme === "file";
  }

  didOpen(doc) {
    if (!this.ready || !this.isPmd(doc)) return;
    const uri = doc.uri.toString();
    if (this.openDocs.has(uri)) return;
    this.openDocs.set(uri, doc.version);
    this.notify("textDocument/didOpen", {
      textDocument: {
        uri,
        languageId: "pmd",
        version: doc.version,
        text: doc.getText(),
      },
    });
  }

  didChange(doc) {
    if (!this.ready || !this.isPmd(doc)) return;
    const uri = doc.uri.toString();
    if (!this.openDocs.has(uri)) {
      this.didOpen(doc);
      return;
    }
    this.openDocs.set(uri, doc.version);
    // Server declares full document sync.
    this.notify("textDocument/didChange", {
      textDocument: { uri, version: doc.version },
      contentChanges: [{ text: doc.getText() }],
    });
  }

  didClose(doc) {
    if (!this.isPmd(doc)) return;
    const uri = doc.uri.toString();
    if (this.openDocs.delete(uri) && this.ready) {
      this.notify("textDocument/didClose", { textDocument: { uri } });
    }
    diagnostics.delete(doc.uri);
  }

  async stop() {
    if (!this.proc || this.proc.killed) return;
    try {
      await Promise.race([
        this.request("shutdown", null),
        new Promise((r) => setTimeout(r, 500)),
      ]);
      this.notify("exit", null);
    } catch {
      // Server already gone; fall through to kill.
    }
    setTimeout(() => {
      if (!this.proc.killed) this.proc.kill();
    }, 500).unref();
  }
}

function toRange(r) {
  return new vscode.Range(
    r.start.line,
    r.start.character,
    r.end.line,
    r.end.character
  );
}

const COMPLETION_KINDS = {
  1: vscode.CompletionItemKind.Text,
  2: vscode.CompletionItemKind.Method,
  3: vscode.CompletionItemKind.Function,
  6: vscode.CompletionItemKind.Variable,
  14: vscode.CompletionItemKind.Keyword,
  21: vscode.CompletionItemKind.Constant,
};

async function activate(context) {
  output = vscode.window.createOutputChannel("Pmd");
  diagnostics = vscode.languages.createDiagnosticCollection("pmd");
  context.subscriptions.push(output, diagnostics);

  const startClient = async () => {
    client = new LspClient(pmdPath());
    try {
      await client.start();
    } catch (err) {
      output.appendLine(`pmd lsp failed to initialize: ${err.message}`);
    }
  };
  await startClient();

  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((doc) => client && client.didOpen(doc)),
    vscode.workspace.onDidChangeTextDocument((e) => client && client.didChange(e.document)),
    vscode.workspace.onDidCloseTextDocument((doc) => client && client.didClose(doc)),
    vscode.commands.registerCommand("pmd.restartLanguageServer", async () => {
      if (client) await client.stop();
      await startClient();
      vscode.window.showInformationMessage("Pmd language server restarted.");
    })
  );

  const selector = { language: "pmd", scheme: "file" };

  context.subscriptions.push(
    vscode.languages.registerDocumentFormattingEditProvider(selector, {
      async provideDocumentFormattingEdits(doc) {
        if (!client || !client.ready) return [];
        const edits = await client.request("textDocument/formatting", {
          textDocument: { uri: doc.uri.toString() },
          options: { tabSize: 2, insertSpaces: true },
        });
        return (edits || []).map(
          (e) => vscode.TextEdit.replace(toRange(e.range), e.newText)
        );
      },
    }),
    vscode.languages.registerCompletionItemProvider(selector, {
      async provideCompletionItems(doc, position) {
        if (!client || !client.ready) return [];
        const result = await client.request("textDocument/completion", {
          textDocument: { uri: doc.uri.toString() },
          position: { line: position.line, character: position.character },
        });
        const items = Array.isArray(result) ? result : result?.items || [];
        return items.map((item) => {
          const completion = new vscode.CompletionItem(
            item.label,
            COMPLETION_KINDS[item.kind] || vscode.CompletionItemKind.Text
          );
          if (item.detail) completion.detail = item.detail;
          if (item.documentation) {
            completion.documentation = new vscode.MarkdownString(
              typeof item.documentation === "string"
                ? item.documentation
                : item.documentation.value
            );
          }
          return completion;
        });
      },
    }),
    vscode.languages.registerHoverProvider(selector, {
      async provideHover(doc, position) {
        if (!client || !client.ready) return null;
        const result = await client.request("textDocument/hover", {
          textDocument: { uri: doc.uri.toString() },
          position: { line: position.line, character: position.character },
        });
        if (!result || !result.contents) return null;
        const contents = Array.isArray(result.contents)
          ? result.contents
          : [result.contents];
        const md = contents.map((c) =>
          new vscode.MarkdownString(typeof c === "string" ? c : c.value)
        );
        return new vscode.Hover(md, result.range ? toRange(result.range) : undefined);
      },
    }),
    vscode.languages.registerDefinitionProvider(selector, {
      async provideDefinition(doc, position) {
        if (!client || !client.ready) return null;
        const result = await client.request("textDocument/definition", {
          textDocument: { uri: doc.uri.toString() },
          position: { line: position.line, character: position.character },
        });
        if (!result) return null;
        const locations = Array.isArray(result) ? result : [result];
        return locations.map(
          (loc) =>
            new vscode.Location(
              vscode.Uri.parse(loc.uri),
              toRange(loc.range)
            )
        );
      },
    })
  );

  const runInTerminal = (subcommand) => async () => {
    const editor = vscode.window.activeTextEditor;
    if (!editor || editor.document.languageId !== "pmd") {
      vscode.window.showWarningMessage("Pmd: open a .pds file first.");
      return;
    }
    await editor.document.save();
    const terminal =
      vscode.window.terminals.find((t) => t.name === "Pmd") ||
      vscode.window.createTerminal("Pmd");
    terminal.show();
    const file = editor.document.uri.fsPath.replace(/"/g, '\\"');
    terminal.sendText(`"${pmdPath()}" ${subcommand} "${file}"`);
  };
  context.subscriptions.push(
    vscode.commands.registerCommand("pmd.checkFile", runInTerminal("check")),
    vscode.commands.registerCommand("pmd.runFile", runInTerminal("run")),
    vscode.commands.registerCommand("pmd.repairFile", runInTerminal("repair")),
    vscode.commands.registerCommand("pmd.auditFile", runInTerminal("audit"))
  );

  // MCP: let VS Code agent mode discover `pmd mcp` (22 tools:
  // check/run/repair/audit/...). Guarded so older VS Code versions
  // without the MCP provider API still load the extension.
  if (
    vscode.lm &&
    typeof vscode.lm.registerMcpServerDefinitionProvider === "function" &&
    typeof vscode.McpStdioServerDefinition === "function"
  ) {
    context.subscriptions.push(
      vscode.lm.registerMcpServerDefinitionProvider("pmd", {
        provideMcpServerDefinitions: () => [
          new vscode.McpStdioServerDefinition("Pmd", pmdPath(), ["mcp"]),
        ],
      })
    );
  }
}

async function deactivate() {
  if (client) await client.stop();
  client = null;
}

module.exports = { activate, deactivate };
