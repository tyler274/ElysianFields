locals {
  effective_max_instances = var.starter_tier_mode ? 1 : var.max_instance_count
  common_labels = merge(
    var.labels,
    {
      environment = var.environment
      starter     = tostring(var.starter_tier_mode)
    }
  )
}

module "artifact_registry" {
  source = "./modules/artifact_registry"

  project_id    = var.project_id
  region        = var.region
  repository_id = var.artifact_repository_id
  labels        = local.common_labels
}

module "downloads_cdn" {
  source = "./modules/downloads_cdn"

  project_id       = var.project_id
  location         = var.region
  bucket_name      = var.downloads_bucket_name
  public_read      = var.downloads_public_read
  cors_origins     = var.downloads_allowed_origins
  enable_cloud_cdn = var.enable_cloud_cdn
  labels           = local.common_labels
}

module "observability_iam" {
  source = "./modules/observability_iam"

  project_id               = var.project_id
  region                   = var.region
  environment              = var.environment
  github_repository        = var.github_repository
  github_repository_id     = var.github_repository_id
  artifact_repository_id      = var.artifact_repository_id
  downloads_bucket_name       = module.downloads_cdn.bucket_name
  gemini_api_key_secret_id    = var.gemini_api_key_secret_id
  enable_gemini_secret_access = var.ai_backend == "gemini_api"
}

module "ai_inference_gpu" {
  source = "./modules/ai_inference_gpu"

  count = var.enable_gpu_llm ? 1 : 0

  project_id            = var.project_id
  region                = var.region
  service_name          = "ef-ai-llm-gpu-${var.environment}"
  container_image       = var.gpu_llm_image
  service_account_email = module.observability_iam.runtime_service_account_email
  max_instance_count    = var.gpu_llm_max_instances
  labels                = local.common_labels
}

module "game_server_cloud_run" {
  source = "./modules/game_server_cloud_run"

  project_id               = var.project_id
  region                   = var.region
  service_name             = "ef-ws-game-gateway-${var.environment}"
  container_image          = var.gateway_image
  service_account_email    = module.observability_iam.runtime_service_account_email
  starter_tier_mode        = var.starter_tier_mode
  min_instance_count       = var.starter_tier_mode ? 0 : var.min_instance_count
  max_instance_count       = local.effective_max_instances
  downloads_base_url       = var.downloads_base_url
  ai_backend               = var.ai_backend
  gemini_api_key_secret_id = var.gemini_api_key_secret_id
  gemini_secret_version    = var.gemini_secret_version
  local_llm_endpoint_url   = var.enable_gpu_llm ? module.ai_inference_gpu[0].service_uri : ""
  allow_unauthenticated    = var.allow_unauthenticated
  labels                   = local.common_labels
}

check "starter_tier_cost_guard" {
  assert {
    condition = (
      !var.starter_tier_mode || (
        var.min_instance_count == 0 &&
        !var.enable_gpu_llm &&
        var.ai_backend == "offline_fallback"
      )
    )
    error_message = "starter_tier_mode = true requires min_instance_count = 0, enable_gpu_llm = false, and ai_backend = offline_fallback."
  }
}

# Cloud Monitoring uptime check and alert policy skeletons (acyclic root placement).
resource "google_monitoring_uptime_check_config" "gateway_healthz" {
  count        = var.enable_uptime_check ? 1 : 0
  project      = var.project_id
  display_name = "ef-ws-game-gateway-${var.environment}-healthz"
  timeout      = "10s"
  period       = "300s"

  http_check {
    path         = "/healthz"
    port         = 443
    use_ssl      = true
    validate_ssl = true
  }

  monitored_resource {
    type = "uptime_url"
    labels = {
      project_id = var.project_id
      host       = trimprefix(module.game_server_cloud_run.service_uri, "https://")
    }
  }
}

resource "google_monitoring_alert_policy" "gateway_uptime_down" {
  count        = var.enable_uptime_check ? 1 : 0
  project      = var.project_id
  display_name = "Elysian Fields Gateway Down (${var.environment})"
  combiner     = "OR"
  enabled      = true

  notification_channels = var.alert_notification_channels

  conditions {
    display_name = "Gateway /healthz uptime failure"
    condition_threshold {
      filter          = "resource.type = \"uptime_url\" AND metric.type = \"monitoring.googleapis.com/uptime_check/check_passed\" AND metric.label.check_id = \"${google_monitoring_uptime_check_config.gateway_healthz[0].uptime_check_id}\""
      comparison      = "COMPARISON_GT"
      threshold_value = 0
      duration        = "300s"

      aggregations {
        alignment_period     = "300s"
        per_series_aligner   = "ALIGN_NEXT_OLDER"
        cross_series_reducer = "REDUCE_COUNT_FALSE"
      }
    }
  }
}
