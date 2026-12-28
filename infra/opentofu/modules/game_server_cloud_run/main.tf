locals {
  effective_max_instances = var.starter_tier_mode ? 1 : var.max_instance_count
}

resource "google_cloud_run_v2_service" "gateway" {
  project  = var.project_id
  location = var.region
  name     = var.service_name
  ingress  = "INGRESS_TRAFFIC_ALL"
  labels   = var.labels

  template {
    service_account = var.service_account_email
    # Long timeout supports stateful WebSocket 4-player Commander sessions.
    timeout                          = "3600s"
    max_instance_request_concurrency = 80

    scaling {
      min_instance_count = var.min_instance_count
      max_instance_count = local.effective_max_instances
    }

    containers {
      image = var.container_image

      ports {
        name           = "http1"
        container_port = 8080
      }

      resources {
        limits = {
          cpu    = "1"
          memory = "1Gi"
        }
        cpu_idle          = true
        startup_cpu_boost = true
      }

      env {
        name  = "EF_DOWNLOADS_BASE_URL"
        value = var.downloads_base_url
      }

      env {
        name  = "EF_AI_BACKEND"
        value = var.ai_backend
      }

      env {
        name  = "EF_LOCAL_LLM_ENDPOINT"
        value = var.local_llm_endpoint_url
      }

      # Referenced exclusively from Secret Manager with an explicit numeric pin;
      # omitted entirely when ai_backend is offline_fallback or local_llm_gpu.
      dynamic "env" {
        for_each = var.ai_backend == "gemini_api" && var.gemini_api_key_secret_id != "" ? [1] : []
        content {
          name = "GEMINI_API_KEY"
          value_source {
            secret_key_ref {
              secret  = var.gemini_api_key_secret_id
              version = var.gemini_secret_version
            }
          }
        }
      }

      startup_probe {
        http_get {
          path = "/healthz"
          port = 8080
        }
        initial_delay_seconds = 2
        period_seconds        = 5
        failure_threshold     = 12
        timeout_seconds       = 3
      }

      liveness_probe {
        http_get {
          path = "/healthz"
          port = 8080
        }
        period_seconds    = 30
        failure_threshold = 3
        timeout_seconds   = 3
      }
    }
  }
  lifecycle {
    precondition {
      condition     = var.min_instance_count <= local.effective_max_instances
      error_message = "min_instance_count must not exceed effective max_instance_count."
    }
  }
}

resource "google_cloud_run_v2_service_iam_member" "public_invoker" {
  count    = var.allow_unauthenticated ? 1 : 0
  project  = var.project_id
  location = var.region
  name     = google_cloud_run_v2_service.gateway.name
  role     = "roles/run.invoker"
  member   = "allUsers"
}
