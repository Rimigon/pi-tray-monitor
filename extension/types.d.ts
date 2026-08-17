// Ambient-объявления для standalone-окружения этого репозитория.
// В реальном окружении pi (~/.pi/agent/extensions) типы приходят из
// установленного пакета @earendil-works/pi-coding-agent; здесь даём
// минимальную заглушку, чтобы редактор/тесты разрешали импорт и node-глобалы.

/// <reference types="node" />

declare module "@earendil-works/pi-coding-agent" {
	export type ExtensionMode = "tui" | "rpc" | "subagent" | string;

	export interface ModelRef {
		provider: string;
		id: string;
	}

	export interface SessionManager {
		getSessionFile(): string | undefined;
	}

	export interface ExtensionContext {
		mode: ExtensionMode;
		cwd: string;
		model: ModelRef | null;
		sessionManager: SessionManager;
	}

	export interface ExtensionEvent {
		type: string;
		toolName?: string;
		isError?: boolean;
		message?: {
			usage?: {
				input?: number;
				output?: number;
				cost?: { total?: number };
			};
		};
		model?: ModelRef;
		turnIndex?: number;
		[key: string]: unknown;
	}

	export type EventHandler<E = ExtensionEvent> = (
		event: E,
		ctx: ExtensionContext,
	) => void | Promise<void>;

	export interface ExtensionAPI {
		on<E = ExtensionEvent>(event: string, handler: EventHandler<E>): void;
	}
}
