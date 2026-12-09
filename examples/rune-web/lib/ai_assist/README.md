# AiAssist

Reusable, opt-in local AI model manager and chat/generation UI for Rune-Web
pages. Runs models locally in the browser through WebLLM (WebGPU). Nothing
downloads until the visitor chooses a model.

```rune
import "path/to/lib/ai_assist/ai_assist.rune"

@WebLLM
model = Qwen2.5-1.5B-Instruct-q4f16_1-MLC
size_mb = 1000

@Logic/app
modules = {"ai": "AiAssist"}  # @Module/AiAssist attaches @Style/ai_assist automatically
action startAi:
    call ai.init

@Page/home
on_mount = startAi
style = app
view:
    AiChatPanel ai="{ai}" module="ai"
    # Or embed just the model manager plugin:
    # AiModelManager ai="{ai}" module="ai"
    # Or single-shot tool generation:
    # AiAssistPanel ai="{ai}" module="ai" system="..." schema="..."
```

## Components
- **`AiModelManager`** (`ai`, `module`): compact status bar + expandable Model Manager showing downloaded models on this device, available models with sizes, download progress, and Load / Download / Remove actions.
- **`AiChatPanel`** (`ai`, `module`, `system?`, `placeholder?`, `title?`): embeds `AiModelManager` above a multi-turn chat UI with starter prompts and live token streaming.
- **`AiAssistPanel`** (`ai`, `module`, `system`, `schema?`, `placeholder?`): embeds `AiModelManager` above a single-shot prompt composer for tool pages.

Run the chat demo locally:
```sh
vectrune examples/rune-web/lib/ai_assist/demo/ai_assist_demo.rune
```

Run the headless logic tests:
```sh
vectrune test examples/rune-web/lib/ai_assist/demo --type logic
```

This is a standalone tool component under the
[Vectrune tool license](../../../../tools/LICENSE.txt). WebLLM is Apache-2.0;
each model keeps its own license (Qwen2.5 models are Apache-2.0; Llama 3.2 uses
Meta's Llama 3.2 Community License).
