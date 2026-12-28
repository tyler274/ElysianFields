mock_provider "google" {}
mock_provider "google-beta" {}

run "starter_tier_clamps_instances_and_disables_gpu" {
  command = plan

  variables {
    project_id          = "your-gcp-project-id"
    environment         = "starter"
    starter_tier_mode   = true
    max_instance_count  = 10
    min_instance_count  = 0
    enable_gpu_llm      = false
    enable_uptime_check = true
  }

  assert {
    condition     = output.effective_max_instance_count == 1
    error_message = "Starter tier must clamp effective max_instance_count to 1."
  }

  assert {
    condition     = length(module.ai_inference_gpu) == 0
    error_message = "enable_gpu_llm = false must provision zero GPU LLM resources."
  }

  assert {
    condition     = module.game_server_cloud_run.request_timeout == "3600s"
    error_message = "Cloud Run WebSocket gateway timeout must be 3600s."
  }
}

run "prod_with_gpu_llm_provisions_single_l4_service" {
  command = plan

  variables {
    project_id          = "your-gcp-project-id"
    environment         = "prod"
    starter_tier_mode   = false
    max_instance_count  = 8
    min_instance_count  = 0
    enable_gpu_llm      = true
    enable_cloud_cdn    = true
    enable_uptime_check = true
  }

  assert {
    condition     = output.effective_max_instance_count == 8
    error_message = "Prod mode must preserve requested max_instance_count."
  }

  assert {
    condition     = length(module.ai_inference_gpu) == 1
    error_message = "enable_gpu_llm = true must provision the L4 GPU LLM module."
  }

  assert {
    condition     = module.game_server_cloud_run.request_timeout == "3600s"
    error_message = "Cloud Run WebSocket gateway timeout must remain 3600s in prod."
  }
}
