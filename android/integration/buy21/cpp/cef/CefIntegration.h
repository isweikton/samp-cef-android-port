#pragma once

namespace SampCefIntegration {
    bool Initialize();
    void Process();
    bool IsInputBlocked();
    void OnGlReset();
    void Shutdown();
}
