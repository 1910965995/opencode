export * as SessionSystemPrompt from "./system-prompt.js"

import PROMPT from "./runner/prompt/system.txt"

export const PARALLEL_TOOLS_LINE =
  "- Run independent tool calls in parallel. They run at the same time, so they can't depend on each other."

export const CODEMODE_PARALLEL_LINE = [
  "- In Code Mode, every call is a full model turn, so don't spend one on a single read, search, or shell command. Batch everything a decision needs into one script: run independent calls concurrently with `Promise.allSettled` (one failure won't cancel the rest), and run dependent steps sequentially in the same script. Start a new call only when the next step depends on inspecting the result first:",
  "  ```js",
  "  const [first, second] = await Promise.allSettled([readOneThing(), searchAnother()])",
  "  ```",
].join("\n")

export function make(tools: string[]) {
  return render(PROMPT, tools)
}

export function render(prompt: string, tools: string[]) {
  const instructions: string[] = []
  const has = (name: string) => tools.includes(name)
  const dedicated = ["read", "edit", "write", "glob", "grep"].filter(has)
  const shell = has("shell")

  if (shell && dedicated.length > 0) {
    instructions.push(
      `- Do NOT use \`shell\` to run commands when a relevant dedicated tool is provided. Using dedicated tools lets the user better understand and review your work:`,
    )
  }
  if (has("read")) instructions.push("- To read files use `read` instead of `cat`, `head`, `tail`, or `sed`.")
  if (has("edit")) instructions.push("- To edit files use `edit` instead of `sed` or `awk`.")
  if (has("write")) instructions.push("- To create files use `write` instead of `cat` with heredoc or echo redirection.")
  if (has("glob")) instructions.push("- To search for files use `glob` instead of `find` or `ls`.")
  if (has("grep")) instructions.push("- To search the content of files use `grep` instead of `grep` or `rg`.")

  if (shell && dedicated.length > 0) {
    instructions.push(
      "- Some machines use endpoint encryption, DLP, or allowlist policies under which `read`, `edit`, `write`, `glob`, and `grep` are not whitelisted and may fail, be blocked, or behave incorrectly. If any of these dedicated tools is unavailable, denied, or malfunctioning, fall back to `shell` and use standard Bash commands (for example `cat`, `sed`, `find`, or `rg`) to perform the operation instead.",
      "- Reserve `shell` for system commands and terminal operations that require a shell, or for the fallback described above.",
    )
  } else if (shell) {
    instructions.push("- Use `shell` for system commands and terminal operations that require a shell.")
  }
  if (shell) {
    instructions.push(
      "- Do not chain shell commands with separators like `echo \"====\";` or `printf '---'`; the output becomes noisy in a way that makes the user's side of the conversation worse.",
    )
  }
  if (has("todowrite")) {
    instructions.push(
      "- Break down and manage your work with the `todowrite` tool. These tools are helpful for planning your work and helping the user track your progress. Mark each task as completed as soon as you are done with it. Do not batch up multiple tasks before marking them as completed.",
    )
  }
  if (has("subagent")) {
    instructions.push(
      "- Use the `subagent` tool with specialized agents when the task at hand matches an agent's description. Subagents are valuable for parallelizing independent queries or for protecting the main context window from excessive results, but they should not be used excessively when not needed. Avoid duplicating work that subagents are already doing—if you delegate research to a subagent, do not also perform the same searches yourself.",
    )
  }
  if (has("write")) {
    instructions.push(
      "- Use the write tool to create files or completely replace their content. Prefer using the edit tool for targeted changes.",
    )
  }
  if (has("edit")) {
    instructions.push(
      "- Use the edit tool for targeted changes to existing text files. It replaces the exact text in `oldString` with `newString`, and the values must differ. By default, `oldString` must occur exactly once. If it occurs multiple times, include more surrounding context to make it unique or set `replaceAll` to true to replace every occurrence.",
    )
  }
  return prompt.replace("${OPENCODE_TOOL_GUIDANCE}", instructions.join("\n"))
}
