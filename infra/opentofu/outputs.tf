output "artifact_registry_repository_url" {
  description = "Docker repository URI for pushing ef-ws-multiplayer-gateway images."
  value       = module.artifact_registry.repository_url
}

output "downloads_bucket_name" {
  description = "GCS bucket storing multi-platform client installers and WASM bundles."
  value       = module.downloads_cdn.bucket_name
}

output "downloads_cdn_backend_name" {
  description = "Cloud CDN backend bucket name when enable_cloud_cdn is true, otherwise null."
  value       = module.downloads_cdn.cdn_backend_bucket_name
}

output "game_gateway_service_uri" {
  description = "HTTPS base URI for the Cloud Run v2 WebSocket game gateway."
  value       = module.game_server_cloud_run.service_uri
}

output "effective_max_instance_count" {
  description = "Effective max_instance_count applied after starter_tier_mode clamping."
  value       = module.game_server_cloud_run.effective_max_instance_count
}

output "ai_gpu_service_uri" {
  description = "Optional L4 GPU LLM service URI when enable_gpu_llm is true, otherwise null."
  value       = var.enable_gpu_llm ? module.ai_inference_gpu[0].service_uri : null
}

output "runtime_service_account_email" {
  description = "Least-privilege runtime service account email attached to Cloud Run services."
  value       = module.observability_iam.runtime_service_account_email
}

output "github_wif_provider_name" {
  description = "Workload Identity Federation provider name for GitHub Actions OIDC auth."
  value       = module.observability_iam.github_wif_provider_name
}
