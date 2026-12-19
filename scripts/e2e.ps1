$ErrorActionPreference = "Stop"
$base = if ($env:API_BASE_URL) { $env:API_BASE_URL } else { "http://127.0.0.1:8080" }

function Invoke-Json($method, $path, $body, $token) {
    $headers = @{ "content-type" = "application/json" }
    if ($token) { $headers["authorization"] = "Bearer $token" }
    $params = @{
        Method = $method
        Uri = "$base$path"
        Headers = $headers
    }
    if ($null -ne $body) { $params.Body = ($body | ConvertTo-Json -Depth 8 -Compress) }
    return Invoke-RestMethod @params
}

Write-Host "Checking health..."
Invoke-RestMethod "$base/health/live" | Out-Null
Invoke-RestMethod "$base/health/ready" | Out-Null

Write-Host "Logging in..."
$session = Invoke-Json POST "/api/v1/auth/login" @{
    email = "demo@example.local"
    password = "demo-password-change-me"
} $null
$token = $session.access_token
$projects = Invoke-Json GET "/api/v1/projects" $null $token
$projectId = $projects.items[0].id

Write-Host "Creating dataset..."
$dataset = Invoke-Json POST "/api/v1/datasets?project_id=$projectId" @{
    name = "e2e-dataset"
    description = "Created by scripts/e2e.ps1"
    tags = @("e2e")
} $token

Write-Host "Submitting evaluation..."
$run = Invoke-Json POST "/api/v1/evaluations?project_id=$projectId" @{
    input = "capital of France"
    output = "Paris"
    expected_output = "Paris"
    reference_context = "Paris is the capital of France."
    metrics = @("exact_match", "rouge_l")
} $token

$detail = $null
for ($i = 0; $i -lt 20; $i++) {
    Start-Sleep -Milliseconds 300
    $detail = Invoke-Json GET "/api/v1/evaluations/$($run.id)" $null $token
    if (@("succeeded", "failed", "partial") -contains $detail.run.status) { break }
}
if (-not $detail.results -or $detail.results.Count -lt 1) {
    throw "evaluation results were not persisted"
}

Write-Host "Ingesting trace..."
$trace = Invoke-Json POST "/api/v1/traces?project_id=$projectId" @{
    name = "e2e-trace"
    status = "ok"
    spans = @(
        @{
            name = "chat.completion"
            kind = "llm_generation"
            provider = "mock"
            model = "mock-small"
            status = "ok"
        }
    )
} $token
Invoke-Json GET "/api/v1/traces/$($trace.trace.id)?project_id=$projectId" $null $token | Out-Null

Write-Host "E2E checks passed for project $projectId dataset $($dataset.id)"
