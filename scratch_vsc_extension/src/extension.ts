import * as vscode from 'vscode';
import * as fs from 'fs';
import * as path from 'path';

type ArgHistoryMap = Record<string, string[]>;

const ARG_HISTORY_KEY = 'clurplens.argHistory';

interface ClurpLensArgs {
	fnName: string;
	needsArgs: boolean;
	uri: vscode.Uri;
}

interface CargoCommandContext {
	cwd: string;
	commandPrefix: string;
}

interface ArgPickItem extends vscode.QuickPickItem {
	value: string;
}

export function activate(context: vscode.ExtensionContext): void {
	context.subscriptions.push(
		vscode.commands.registerCommand('clurplens.helloWorld', () => {
			vscode.window.showInformationMessage('Hello World from clurplens!');
		})
	);

	context.subscriptions.push(
		vscode.languages.registerCodeLensProvider({ language: 'rust' }, new ClurpCodeLensProvider())
	);

	context.subscriptions.push(
		vscode.commands.registerCommand('clurplens.runClurp', async (args: ClurpLensArgs) => {
			try {
				await handleClurpAction(context, args, 'run');
			} catch (error) {
				void vscode.window.showErrorMessage(`Failed to run clurp command: ${String(error)}`);
			}
		})
	);

	context.subscriptions.push(
		vscode.commands.registerCommand('clurplens.copyClurp', async (args: ClurpLensArgs) => {
			try {
				await handleClurpAction(context, args, 'copy');
			} catch (error) {
				void vscode.window.showErrorMessage(`Failed to copy clurp command: ${String(error)}`);
			}
		})
	);
}

export function deactivate(): void {
	// No-op
}

class ClurpCodeLensProvider implements vscode.CodeLensProvider {
	provideCodeLenses(document: vscode.TextDocument): vscode.CodeLens[] {
		const text = document.getText();
		const lenses: vscode.CodeLens[] = [];
		const re = /#\s*\[\s*clurp\s*\][\s\S]*?\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(([^)]*)\)/g;

		for (const match of text.matchAll(re)) {
			const fnName = match[1];
			const argsText = match[2] ?? '';
			const needsArgs = argsText.trim().length > 0;
			const idx = match.index ?? 0;
			const pos = document.positionAt(idx);
			const range = new vscode.Range(pos, pos);
			const lensArgs: ClurpLensArgs = { fnName, needsArgs, uri: document.uri };

			lenses.push(
				new vscode.CodeLens(range, {
					title: '▶ Run',
					tooltip: 'Run this clurp function in a terminal',
					command: 'clurplens.runClurp',
					arguments: [lensArgs]
				})
			);

			lenses.push(
				new vscode.CodeLens(range, {
					title: '⧉ Copy',
					tooltip: 'Copy the clurp command line to clipboard',
					command: 'clurplens.copyClurp',
					arguments: [lensArgs]
				})
			);
		}

		return lenses;
	}
}

async function handleClurpAction(
	extensionContext: vscode.ExtensionContext,
	lensArgs: ClurpLensArgs,
	action: 'run' | 'copy'
): Promise<void> {
	const cargo = resolveCargoCommandContext(lensArgs.uri);
	if (!cargo) {
		void vscode.window.showErrorMessage('Could not find a Cargo.toml for this file.');
		return;
	}

	const argsText = await resolveArgsText(extensionContext, lensArgs.fnName, lensArgs.needsArgs);
	if (argsText === undefined) {
		return;
	}

	const command = buildClurpCommand(cargo.commandPrefix, lensArgs.fnName, argsText);

	if (action === 'run') {
		const terminal = vscode.window.createTerminal({ name: 'clurp', cwd: cargo.cwd });
		terminal.show();
		terminal.sendText(command);
	} else {
		await vscode.env.clipboard.writeText(command);
		void vscode.window.showInformationMessage(`Copied command for ${lensArgs.fnName}`);
	}

	if (lensArgs.needsArgs && argsText.trim().length > 0) {
		storeArgHistory(extensionContext, lensArgs.fnName, argsText);
	}
}

async function resolveArgsText(
	extensionContext: vscode.ExtensionContext,
	fnName: string,
	needsArgs: boolean
): Promise<string | undefined> {
	if (!needsArgs) {
		return '';
	}

	const historyMap = getArgHistory(extensionContext);
	return await pickArgsWithHistory(fnName, historyMap);
}

async function pickArgsWithHistory(fnName: string, historyMap: ArgHistoryMap): Promise<string | undefined> {
	const seen = new Set<string>();
	const items: ArgPickItem[] = [];
	const pushItem = (value: string, detail: string): void => {
		if (value.trim().length === 0 || seen.has(value)) {
			return;
		}
		seen.add(value);
		items.push({ label: value, detail, value });
	};

	for (const value of historyMap[fnName] ?? []) {
		pushItem(value, `From ${fnName}`);
	}

	for (const [historyFn, values] of Object.entries(historyMap)) {
		if (historyFn === fnName) {
			continue;
		}
		for (const value of values) {
			pushItem(value, `From ${historyFn}`);
		}
	}

	return await new Promise<string | undefined>((resolve) => {
		const quickPick = vscode.window.createQuickPick<ArgPickItem>();
		quickPick.title = `Args for ${fnName}`;
		quickPick.placeholder = 'Type args and press Enter, or pick from history';
		quickPick.matchOnDetail = true;
		quickPick.items = items;
		quickPick.ignoreFocusOut = true;

		const disposables: vscode.Disposable[] = [];
		const finalize = (value: string | undefined): void => {
			for (const disposable of disposables) {
				disposable.dispose();
			}
			quickPick.hide();
			quickPick.dispose();
			resolve(value);
		};

		disposables.push(
			quickPick.onDidAccept(() => {
				const typed = quickPick.value.trim();
				if (typed.length > 0) {
					finalize(typed);
					return;
				}

				const selected = quickPick.selectedItems[0]?.value;
				if (selected) {
					finalize(selected);
					return;
				}

				finalize(undefined);
			})
		);

		disposables.push(
			quickPick.onDidHide(() => {
				finalize(undefined);
			})
		);

		quickPick.show();
	});
}

function resolveCargoCommandContext(uri: vscode.Uri): CargoCommandContext | undefined {
	const filePath = uri.fsPath;
	const cargoTomls = findCargoTomlsUpward(path.dirname(filePath));
	if (cargoTomls.length === 0) {
		return undefined;
	}

	const nearestCargoToml = cargoTomls[0];
	const nearestPackageName = parsePackageName(nearestCargoToml);
	const workspaceCargoToml = cargoTomls.find((cargoTomlPath) => hasWorkspaceSection(cargoTomlPath));

	const binName = resolveBinName(filePath, path.dirname(nearestCargoToml));
	const binFlag = binName ? ` --bin ${binName}` : '';

	if (workspaceCargoToml && nearestPackageName) {
		return {
			cwd: path.dirname(workspaceCargoToml),
			commandPrefix: `cargo run -p ${nearestPackageName}${binFlag}`
		};
	}

	return {
		cwd: path.dirname(nearestCargoToml),
		commandPrefix: `cargo run${binFlag}`
	};
}

function resolveBinName(filePath: string, crateRoot: string): string | undefined {
	const binDir = path.join(crateRoot, 'src', 'bin');
	const normalized = path.normalize(filePath);
	const normalizedBinDir = path.normalize(binDir) + path.sep;

	if (!normalized.startsWith(normalizedBinDir)) {
		return undefined;
	}

	const relative = normalized.slice(normalizedBinDir.length);
	// Only match top-level files in src/bin/, not nested directories
	if (relative.includes(path.sep)) {
		return undefined;
	}

	return path.basename(relative, '.rs');
}

function findCargoTomlsUpward(startDir: string): string[] {
	const found: string[] = [];
	let current = startDir;

	while (true) {
		const candidate = path.join(current, 'Cargo.toml');
		if (fs.existsSync(candidate)) {
			found.push(candidate);
		}

		const parent = path.dirname(current);
		if (parent === current) {
			break;
		}
		current = parent;
	}

	return found;
}

function parsePackageName(cargoTomlPath: string): string | undefined {
	const text = readTextFileSafe(cargoTomlPath);
	if (!text) {
		return undefined;
	}

	const pkgSectionMatch = /^\s*\[package\]\s*$/m.exec(text);
	if (!pkgSectionMatch) {
		return undefined;
	}

	const sectionStart = (pkgSectionMatch.index ?? 0) + pkgSectionMatch[0].length;
	const afterPackage = text.slice(sectionStart);
	const nextSection = /^\s*\[[^\]]+\]\s*$/m.exec(afterPackage);
	const scoped = nextSection ? afterPackage.slice(0, nextSection.index) : afterPackage;
	const nameMatch = scoped.match(/^\s*name\s*=\s*"([^"]+)"/m);
	return nameMatch ? nameMatch[1] : undefined;
}

function hasWorkspaceSection(cargoTomlPath: string): boolean {
	const text = readTextFileSafe(cargoTomlPath);
	if (!text) {
		return false;
	}
	return /^\s*\[workspace\]\s*$/m.test(text);
}

function readTextFileSafe(filePath: string): string | undefined {
	try {
		return fs.readFileSync(filePath, 'utf8');
	} catch {
		return undefined;
	}
}

function getArgHistory(context: vscode.ExtensionContext): ArgHistoryMap {
	return context.workspaceState.get<ArgHistoryMap>(ARG_HISTORY_KEY, {});
}

function storeArgHistory(context: vscode.ExtensionContext, fnName: string, argsText: string): void {
	const historyMap = getArgHistory(context);
	const previous = historyMap[fnName] ?? [];
	const deduped = [argsText, ...previous.filter((entry) => entry !== argsText)];
	historyMap[fnName] = deduped.slice(0, 30);
	void context.workspaceState.update(ARG_HISTORY_KEY, historyMap);
}

function buildClurpCommand(prefix: string, fnName: string, argsText: string): string {
	const trimmed = argsText.trim();
	if (trimmed.length === 0) {
		return `${prefix} -- ${fnName}`;
	}
	return `${prefix} -- ${fnName} ${trimmed}`;
}

