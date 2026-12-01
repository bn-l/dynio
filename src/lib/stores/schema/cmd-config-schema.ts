

export interface ListDisplayOptions {
    /**
     * Displays only this many characters plus per item.
     * @default 200
     */
    maxLineLength?: number;
    /**
     * Character(s) to split the output into lines. 
     * Defaults to newlines.
     * @default "\n"
     */
    lineSplitter?: string;
    /**
     * Regular expression to split the output into lines as an array where the first
     * item is the regex body and the second is the flags.
     */
    lineSplitterRegex?: string[];
    /**
     * Value in rem.
     */
    fontSize?: number;
    /**
     * Hides the number of lines received in the top left of the tray / panel under the input box
     * @default false
     */
    hideCount?: boolean;
}

export interface SingleDisplayOptions {
    /**
     * Outputs under this size are shown using large size; over using small.
     * @default 25
     */
    sizeBreakPoint?: number;
    /**
     * Font size when output length < sizeBreakPoint. Any valid int or float.
     * @default 1.5
     */
    largeSize?: number;
    /**
     * Output string length > sizeBreakPoint. Any valid tailwind font size.
     * @default 1.2
     */
    smallSize?: number;
    /**
     * Whether output is JSON.
     * @default true
     */
    json?: boolean;
    /**
     * Json path to the data you want in the form: levelOne.levelTwo.levelThree.
     * @default "choices.0.message.content"
     */
    jsonPath?: string;
}

export interface LlmDisplayOptions {
    /**
     * Font size for longer outputs (rem).
     * @default 0.8
     */
    smallSize?: number;
    /**
     * Font size for short outputs (rem).
     * @default 1.0
     */
    largeSize?: number;
    /**
     * Output length threshold for font size switching.
     * @default 100
     */
    sizeBreakPoint?: number;
    /**
     * How to handle thinking blocks.
     * - "none": Render as-is (no special handling)
     * - "keepHidden": Show "🧠 thinking... <count>" while thinking, disappear when normal tokens arrive
     * - "showWhileThinking": Show thinking content greyed/italic, disappear when normal tokens arrive
     * - "show": Show thinking greyed/italic AND normal tokens
     * @default "none"
     */
    thinkingDisplay?: "none" | "keepHidden" | "showWhileThinking" | "show";
    /**
     * Regex pattern to match opening thinking tag.
     * @default "<thinking>|<think>|<\\|thinking\\|>|\\[thinking\\]"
     */
    thinkingOpenPattern?: string;
    /**
     * Regex pattern to match closing thinking tag.
     * @default "</thinking>|</think>|<\\|/thinking\\|>|\\[/thinking\\]"
     */
    thinkingClosePattern?: string;
}


export interface EmptyDisplayOptions {
    
}


export interface GeneralDisplayOptions {
    /**
     * Whether to parse ansii colors (nb: color might not be accurate)
     * @default true
     */
    parseAnsiColors?: boolean;
    /**
     * Whether to reverse the output
     * @default false
     */
    reverse?: boolean;

    emptyDisplayOptions?: EmptyDisplayOptions;
    /**
     * Regex pattern to filter out matching stderr lines. Lines matching this pattern will be hidden.
     */
    stderrFilterRegex?: string;
}



/**
 * Shared options that apply to all activation actions.
 */
interface BaseActivationOptions {
    /**
     * Regex to extract text from each split line for use in the enterAction in this config.
     * Don't pre/post-fix with /.
     */
    extractorRegexBody?: string;
    /**
     * Regex flags to extract text from each split line for use in the enterAction in this config.
     * Must have set extractorRegex. Don't pre/post-fix with /.
     * @example "gi"
     */
    extractorFlags?: string;
    /**
     * Regex group to extract text from each split line for use in the enterAction in this config.
     * Must have set extractorRegex. Don't pre/post-fix with /.
     */
    extractorGroup?: number;
    /**
     * Treats the extracted text (the whole line if there's no extractor) as a file path:
     * 1. List rows get an icon for the file's type, guessed from its extension.
     * 2. Control or Cmd (on mac) + O opens the folder it's in, or errors if it isn't a path.
     * @default false
     */
    isPath?: boolean;
    /**
     * Hide window after activation (copy, open, command, or reveal).
     * @default true
     */
    hideOnActivation?: boolean;
    /**
     * Text for this action in the status bar, in place of the action's name.
     * @example "copy id"
     */
    label?: string;
    /**
     * A second action, run with Shift+Enter (Cmd/Ctrl+Shift+Enter if runOnEnter is true) on the
     * same extracted text as Enter.
     */
    secondaryAction?: SecondaryAction;
}

/**
 * Text that labels an action in the status bar.
 */
interface ActionLabel {
    /**
     * Text for this action in the status bar, in place of the action's name.
     * @example "open"
     */
    label?: string;
}

interface CopyAction {
    /**
     * Copy extracted text to clipboard.
     * @default "copy"
     */
    activateAction?: "copy";
}

interface OpenAction {
    /**
     * Open extracted text as a path or URL in the default application.
     */
    activateAction: "open";
}

interface CommandAction {
    /**
     * Run a command with the extracted text as an argument.
     */
    activateAction: "command";
    /**
     * Path to the command executable.
     */
    commandPath: string;
    /**
     * Arguments for the command. The extracted text is appended as the final argument.
     * @example ["--file"]
     */
    commandArguments?: string[];
    /**
     * Working directory for the command.
     */
    commandCurrentDir?: string;
}

/**
 * What an action does with the extracted text: copy it, open it, or run a command with it.
 */
export type ActivationAction = CopyAction | OpenAction | CommandAction;

/**
 * The action run with Shift+Enter.
 */
export type SecondaryAction =
    | (CopyAction & ActionLabel)
    | (OpenAction & ActionLabel)
    | (CommandAction & ActionLabel);

/**
 * Discriminated union for activation options based on activateAction.
 */
export type ActivationOptions =
    | (BaseActivationOptions & CopyAction)
    | (BaseActivationOptions & OpenAction)
    | (BaseActivationOptions & CommandAction);

export type ModeConfig =
    {
        /**
         * Shows item in a list with arrow keys to change selection and enter to activate.
         */
        mode: "list";
        /**
         * Display options. Use {} for default options.
         */
        displayOptions: ListDisplayOptions & GeneralDisplayOptions;
        activationOptions: ActivationOptions;
    }
    | {
        /**
         * For non-list type output (e.g. JSON responses).
         */
        mode: "single";
        /**
         * Display options. Use {} for default options.
         */
        displayOptions: SingleDisplayOptions & GeneralDisplayOptions;
        activationOptions: ActivationOptions;
    }
    | {
        /**
         * For LLM output with markdown rendering and thinking block support.
         */
        mode: "llm";
        /**
         * Display options. Use {} for default options.
         */
        displayOptions: LlmDisplayOptions & GeneralDisplayOptions;
    };


export type CmdConfigItem = {
    /**
     * Absolute path to cmd or the name of a command that can run in the default shell.
     * @example
     * "C:\\Some Path\\To Some\\program.exe"
     * @example
     * "/somepath/tosome/program"
     */
    command: string;
    modeConfig: ModeConfig;
    /**
     * Short description of what the program does
     */
    description?: string;
    /**
     * Arguments for the cmd
     * @example ["-n", 100]
     */
    arguments?: string[];
    /**
     * Current directory where the command executes
     */
    currentDir?: string;
    /**
     * From 1-9, pressing alt+shift+hotkeyNumber will set the cmd as active.
     */
    hotkeyNumber?: 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9;
    /**
     * Input placeholder text. Useful for differentiating between different commands.
     * @default "Input"
     */
    placeholderText?: string;
    /**
     * Milliseconds until the no output message is shown. Helps to prevent display flashing.
     *  May need to be adjusted depending on how fast the command runs.
     * @default 800
     */
    noOutputTimeoutMs?: number;
    /**
     * Whether to run only on enter. If false (the default) the command will be run on every key
     * stroke. **Note!**: To activate a result if runOnEnter is true, press cmd/ctrl + enter 
     * (vs just enter when runOnEnter is false).
     * @default false
     */
    runOnEnter?: boolean;
    /**
     * Run the command when the input is empty too (it gets "" as its argument), instead of
     * stopping it and clearing the output. With runOnEnter, Enter in an empty bar runs it.
     * Without, deleting the last character runs it.
     * @default false
     */
    runOnEmptyInput?: boolean;
};

/**
 * @default 
 * Will use the basename of the cmd from the path by default.
 * E.g. For: "C:\\Some Path\\To Some\\program.exe", name will be: "program" 
 */
export type CmdName = string;

export interface CmdConfig {
    [cmdName: CmdName]: CmdConfigItem;
}
